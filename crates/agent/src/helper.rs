//! Proceso auxiliar de sensores (`hwdash-sensors.exe`, C# +
//! LibreHardwareMonitorLib). El agente lo lanza como hijo y le pide una
//! lectura por línea: escribe `\n` en su stdin y lee una línea JSON con la
//! forma de `/data.json` de LHM. Así no hace falta la app de LHM abierta ni
//! un puerto extra, y corre en el mismo contexto que el servicio
//! (LocalSystem, sin sesión).
//!
//! Si el hijo muere o no responde, se mata y se relanza con espera
//! exponencial; mientras tanto las métricas que aporta quedan en `null`.

use crate::lhm::{LhmReading, collect_sensors, interpret};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// La primera lectura incluye `Computer.Open()`, que puede tardar segundos.
const FIRST_READ_TIMEOUT: Duration = Duration::from_secs(20);
const READ_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_BACKOFF: Duration = Duration::from_secs(60);

struct Running {
    child: Child,
    stdin: ChildStdin,
    stdout: Lines<BufReader<ChildStdout>>,
    answered: bool,
}

pub struct SensorHelper {
    program: PathBuf,
    args: Vec<String>,
    running: Option<Running>,
    retry_at: Instant,
    backoff: Duration,
}

impl SensorHelper {
    pub fn new(program: PathBuf, args: Vec<String>) -> Self {
        Self {
            program,
            args,
            running: None,
            retry_at: Instant::now(),
            backoff: Duration::from_secs(2),
        }
    }

    pub fn describe(&self) -> String {
        self.program.display().to_string()
    }

    fn spawn(&mut self) -> Result<(), String> {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            // CREATE_NO_WINDOW: sin consola visible si se ejecuta a mano.
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("no se pudo lanzar {}: {e}", self.program.display()))?;
        let stdin = child.stdin.take().ok_or("sin stdin")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("sin stdout")?).lines();
        if let Some(stderr) = child.stderr.take() {
            // El diagnóstico del helper (hardware detectado, errores) va al log del agente.
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    tracing::info!("sensores: {l}");
                }
            });
        }
        self.running = Some(Running {
            child,
            stdin,
            stdout,
            answered: false,
        });
        Ok(())
    }

    fn fail(&mut self, err: String) -> Result<LhmReading, String> {
        if let Some(mut r) = self.running.take() {
            let _ = r.child.start_kill();
        }
        self.retry_at = Instant::now() + self.backoff;
        self.backoff = (self.backoff * 2).min(MAX_BACKOFF);
        Err(err)
    }

    pub async fn read(&mut self) -> Result<LhmReading, String> {
        if self.running.is_none() {
            if Instant::now() < self.retry_at {
                return Err("helper de sensores en espera de reinicio".into());
            }
            if let Err(e) = self.spawn() {
                return self.fail(e);
            }
        }
        let r = self.running.as_mut().expect("helper en marcha");
        let timeout = if r.answered {
            READ_TIMEOUT
        } else {
            FIRST_READ_TIMEOUT
        };

        if let Err(e) = r.stdin.write_all(b"\n").await {
            return self.fail(format!("helper cerrado: {e}"));
        }
        let _ = r.stdin.flush().await;

        let line = match tokio::time::timeout(timeout, r.stdout.next_line()).await {
            Ok(Ok(Some(l))) => l,
            Ok(Ok(None)) => return self.fail("el helper terminó".into()),
            Ok(Err(e)) => return self.fail(format!("error leyendo del helper: {e}")),
            Err(_) => return self.fail(format!("el helper no respondió en {timeout:?}")),
        };
        let json: serde_json::Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => return self.fail(format!("JSON inválido del helper: {e}")),
        };
        r.answered = true;
        self.backoff = Duration::from_secs(2);
        Ok(interpret(&collect_sensors(&json)))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str) -> SensorHelper {
        SensorHelper::new("/bin/sh".into(), vec!["-c".into(), script.into()])
    }

    #[tokio::test]
    async fn reads_one_reading_per_request() {
        let mut h = sh(
            r#"n=0; while read _; do n=$((n+1)); echo "{\"Text\":\"root\",\"Children\":[{\"Text\":\"CPU\",\"HardwareId\":\"/amdcpu/0\",\"Children\":[{\"Text\":\"Core (Tctl/Tdie)\",\"SensorId\":\"/amdcpu/0/temperature/2\",\"Type\":\"Temperature\",\"RawValue\":$((50+n))}]}]}"; done"#,
        );
        assert_eq!(h.read().await.unwrap().cpu_temp_c, Some(51.0));
        assert_eq!(h.read().await.unwrap().cpu_temp_c, Some(52.0));
    }

    #[tokio::test]
    async fn dead_helper_backs_off_and_restarts() {
        let mut h = sh("exit 0");
        assert!(h.read().await.is_err());
        // En espera: no relanza inmediatamente.
        let e = h.read().await.unwrap_err();
        assert!(e.contains("espera"), "{e}");
        h.retry_at = Instant::now();
        assert!(h.read().await.is_err());
    }

    #[tokio::test]
    async fn missing_program_is_an_error_not_a_panic() {
        let mut h = SensorHelper::new("/no/existe/hwdash-sensors".into(), vec![]);
        assert!(h.read().await.unwrap_err().contains("no se pudo lanzar"));
    }
}
