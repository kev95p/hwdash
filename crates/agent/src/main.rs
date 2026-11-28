//! hwdash-agent: se instala en cada equipo monitorizado. Muestrea las
//! métricas en segundo plano (≈1 Hz) y sirve la última muestra en
//! `GET /v1/sample` con el formato común de `hwdash-protocol`.
//!
//! El handler HTTP nunca toca sensores: devuelve la muestra en caché, así una
//! petición del dashboard no puede bloquearse por un sensor lento.

mod docker;
mod helper;
mod lhm;
#[cfg(target_os = "macos")]
mod macos;
mod network;
#[cfg(any(windows, all(target_os = "linux", not(target_env = "musl"))))]
mod nvml;
mod router;
mod rpi;
mod sampler;
mod sysfs;
#[cfg(windows)]
mod winsvc;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use clap::Parser;
use hwdash_protocol::Sample;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

#[derive(Parser, Debug, Clone)]
#[command(version, about = "Agente de métricas de hwdash")]
pub struct Args {
    /// Dirección de escucha. Usa la IP de la LAN o 0.0.0.0 para que la Orange Pi pueda consultarlo.
    #[arg(long, env = "HWDASH_AGENT_LISTEN", default_value = "0.0.0.0:9123")]
    listen: SocketAddr,
    /// Consultar clientes de GL.iNet y enlace WAN mediante ubus (OpenWrt).
    #[arg(long)]
    router: bool,

    /// Periodo de muestreo en milisegundos.
    #[arg(long, env = "HWDASH_AGENT_INTERVAL_MS", default_value_t = 1000)]
    interval_ms: u64,

    /// Token compartido opcional. Si se define, se exige `Authorization: Bearer <token>`.
    #[arg(long, env = "HWDASH_AGENT_TOKEN")]
    token: Option<String>,

    /// Leer el token de un fichero (evita que aparezca en la línea de comandos del servicio).
    #[arg(long, env = "HWDASH_AGENT_TOKEN_FILE", conflicts_with = "token")]
    token_file: Option<std::path::PathBuf>,

    /// Ruta del helper de sensores (hwdash-sensors.exe). Por defecto, el que
    /// esté junto al agente. "off" para no usarlo.
    #[arg(long, env = "HWDASH_SENSORS_HELPER")]
    sensors_helper: Option<String>,

    /// Usar la app LibreHardwareMonitor (servidor web, p. ej.
    /// http://127.0.0.1:8085/data.json) en lugar del helper. "off" desactiva.
    /// Si no hay helper, en Windows se intenta esa URL por defecto.
    #[arg(long, env = "HWDASH_LHM_URL")]
    lhm_url: Option<String>,

    /// Usuario de LibreHardwareMonitor si tiene la autenticación activada.
    #[arg(long, env = "HWDASH_LHM_USER")]
    lhm_user: Option<String>,

    #[arg(long, env = "HWDASH_LHM_PASSWORD", hide_env_values = true)]
    lhm_password: Option<String>,

    /// No intentar cargar NVML.
    #[arg(long)]
    no_nvml: bool,

    /// API de Docker de sólo lectura (un proxy que sólo permita
    /// `GET /containers/json`, p. ej. http://127.0.0.1:2375). Activa la vista
    /// de servidor en el dashboard. Nunca apuntes al socket de Docker.
    #[arg(long, env = "HWDASH_DOCKER_URL")]
    docker_url: Option<String>,

    /// Frigate: nombre de su contenedor (requiere --docker-url) o URL de su
    /// API interna (p. ej. http://172.18.0.3:5000).
    #[arg(long, env = "HWDASH_FRIGATE")]
    frigate: Option<String>,

    /// Imprime una muestra en JSON y termina (diagnóstico).
    #[arg(long)]
    once: bool,

    /// Ejecutar como servicio de Windows (lo usa el administrador de servicios; ver deploy/windows).
    #[cfg(windows)]
    #[arg(long)]
    service: bool,

    /// Escribir el log en este fichero en lugar de la salida estándar.
    #[arg(long, env = "HWDASH_AGENT_LOG_FILE")]
    log_file: Option<std::path::PathBuf>,
}

/// Compilación (commit) con que se generó el binario; `dev` fuera de
/// `scripts/build-release.sh`. La pantalla avisa si no coincide con la del
/// servidor de la Pi.
pub const BUILD: &str = match option_env!("HWDASH_BUILD") {
    Some(b) => b,
    None => "dev",
};

/// `hwdash-agent/0.1.0+b74ee97`: va en `host.agent` de cada muestra.
pub fn agent_version() -> String {
    format!("hwdash-agent/{}+{BUILD}", env!("CARGO_PKG_VERSION"))
}

struct Shared {
    latest: RwLock<Option<(Instant, Sample)>>,
    token: Option<String>,
    max_age: Duration,
    docker: Option<Arc<docker::DockerWatch>>,
}

impl Shared {
    fn authorized(&self, headers: &HeaderMap) -> bool {
        let Some(token) = &self.token else {
            return true;
        };
        headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .is_some_and(|t| t == token)
    }
}

fn init_logging(file: Option<&std::path::Path>) {
    let filter =
        tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    match file.and_then(|p| {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .ok()
    }) {
        Some(f) => builder
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(f))
            .init(),
        None => builder.init(),
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime de tokio")
}

fn main() {
    let args = Args::parse();

    #[cfg(windows)]
    if args.service {
        return winsvc::run(args);
    }

    init_logging(args.log_file.as_deref());
    let result = runtime().block_on(run(args, async {
        let _ = tokio::signal::ctrl_c().await;
    }));
    if let Err(e) = result {
        tracing::error!("{e}");
        std::process::exit(1);
    }
}

pub async fn run(
    args: Args,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<(), String> {
    let docker = args
        .docker_url
        .clone()
        .filter(|u| !u.trim().is_empty())
        .map(|url| {
            let frigate = args.frigate.clone().filter(|f| !f.trim().is_empty());
            tracing::info!(
                "contenedores: Docker en {url}{}",
                frigate
                    .as_deref()
                    .map(|f| format!(", Frigate «{f}»"))
                    .unwrap_or_default()
            );
            Arc::new(docker::DockerWatch::start(url, frigate))
        });
    let mut sampler = sampler::Sampler::new(sampler::SamplerOptions {
        lhm: cpu_sensor_source(&args),
        nvml: !args.no_nvml,
        docker: docker.clone(),
        router: args.router,
    });

    if args.once {
        // El uso de CPU necesita dos lecturas separadas en el tiempo.
        sampler.sample().await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let s = sampler.sample().await;
        println!("{}", serde_json::to_string_pretty(&s).unwrap());
        return Ok(());
    }

    let interval = Duration::from_millis(args.interval_ms.max(250));
    let shared = Arc::new(Shared {
        latest: RwLock::new(None),
        token: validated_token(match &args.token_file {
            Some(p) => Some(
                std::fs::read_to_string(p)
                    .map_err(|e| format!("no se pudo leer el token de {}: {e}", p.display()))?
                    .trim()
                    .to_string(),
            ),
            None => args.token.clone(),
        })?,
        // Si el muestreo se detiene, no servir datos viejos como si fueran actuales.
        max_age: interval * 5,
        docker,
    });

    let bg = shared.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(interval);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let s = sampler.sample().await;
            *bg.latest.write().await = Some((Instant::now(), s));
        }
    });

    let app = Router::new()
        .route("/v1/sample", get(get_sample))
        .route("/v1/frigate/{camera}/latest.jpg", get(get_frigate_image))
        .route("/healthz", get(|| async { "ok" }))
        .with_state(shared);

    let listener = tokio::net::TcpListener::bind(args.listen)
        .await
        .map_err(|e| format!("no se pudo escuchar en {}: {e}", args.listen))?;
    tracing::info!(
        "{} escuchando en http://{}/v1/sample",
        agent_version(),
        args.listen
    );
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
        .map_err(|e| e.to_string())
}

/// Un token configurado vacío es un error, nunca activa acceso sin autenticación.
fn validated_token(token: Option<String>) -> Result<Option<String>, String> {
    token
        .map(|token| {
            let token = token.trim();
            if token.is_empty() {
                Err("el token configurado está vacío; el agente no puede arrancar".into())
            } else {
                Ok(token.to_string())
            }
        })
        .transpose()
}

/// Elige de dónde salen temperatura/potencia de CPU (y la GPU no NVIDIA):
/// 1. `--lhm-url <url>` explícito: la app LibreHardwareMonitor.
/// 2. El helper `hwdash-sensors(.exe)` junto al agente (o `--sensors-helper`).
/// 3. En Windows, la app LHM en su puerto por defecto, por si está abierta.
fn cpu_sensor_source(args: &Args) -> Option<lhm::LhmSource> {
    let off = |v: &Option<String>| matches!(v.as_deref(), Some("off") | Some(""));
    let http = |url: String| {
        let auth = args
            .lhm_user
            .clone()
            .map(|u| (u, args.lhm_password.clone().unwrap_or_default()));
        lhm::LhmSource::Http(lhm::LhmClient::new(url, auth))
    };

    if let Some(url) = args.lhm_url.as_ref().filter(|_| !off(&args.lhm_url)) {
        return Some(http(url.clone()));
    }
    if !off(&args.sensors_helper) {
        let path = match &args.sensors_helper {
            Some(p) => Some(std::path::PathBuf::from(p)),
            None => std::env::current_exe().ok().and_then(|exe| {
                let name = if cfg!(windows) {
                    "hwdash-sensors.exe"
                } else {
                    "hwdash-sensors"
                };
                let p = exe.with_file_name(name);
                p.exists().then_some(p)
            }),
        };
        if let Some(p) = path {
            return Some(lhm::LhmSource::Helper(Box::new(helper::SensorHelper::new(
                p,
                vec![],
            ))));
        }
    }
    if cfg!(windows) && !off(&args.lhm_url) {
        return Some(http("http://127.0.0.1:8085/data.json".into()));
    }
    None
}

/// Última imagen de una cámara de Frigate (para la vista de cámara de la Pi).
async fn get_frigate_image(
    State(st): State<Arc<Shared>>,
    Path(camera): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !st.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(d) = &st.docker else {
        return (StatusCode::NOT_FOUND, "Frigate no configurado").into_response();
    };
    match d.frigate_image(&camera).await {
        Ok((ct, body)) => (
            [
                (header::CONTENT_TYPE, ct),
                (header::CACHE_CONTROL, "no-store".to_string()),
            ],
            body,
        )
            .into_response(),
        Err((code, msg)) => (
            StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_GATEWAY),
            msg,
        )
            .into_response(),
    }
}

async fn get_sample(State(st): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !st.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match &*st.latest.read().await {
        Some((at, s)) if at.elapsed() <= st.max_age => {
            ([(header::CACHE_CONTROL, "no-store")], Json(s.clone())).into_response()
        }
        _ => (StatusCode::SERVICE_UNAVAILABLE, "sin muestra reciente").into_response(),
    }
}

#[cfg(test)]
mod token_tests {
    use super::*;

    #[test]
    fn configured_empty_token_never_disables_authentication() {
        assert_eq!(validated_token(None).unwrap(), None);
        for empty in ["", "\n", " \r\n"] {
            assert!(validated_token(Some(empty.into())).is_err());
        }
        assert_eq!(
            validated_token(Some(" token-de-prueba\n".into())).unwrap(),
            Some("token-de-prueba".into())
        );
    }
}
