//! Raspberry Pi 5: potencia del raíl VDD_CORE del PMIC (A × V).
//! No incluye los demás raíles, periféricos ni pérdidas de la fuente.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

const READ_TIMEOUT: Duration = Duration::from_millis(300);

pub fn has_pmic_adc(root: &Path) -> bool {
    std::fs::read_to_string(root.join("proc/device-tree/model"))
        .ok()
        .is_some_and(|s| s.starts_with("Raspberry Pi 5 Model "))
}

/// Emparejar sólo corriente y tensión de VDD_CORE de la misma consulta.
fn core_power(adc: &str) -> Option<f64> {
    fn value(adc: &str, name: &str, kind: &str, unit: char) -> Option<f64> {
        let mut rows = adc.lines().filter_map(|line| {
            let mut fields = line.split_whitespace();
            (fields.next()? == name).then_some(fields)
        });
        let mut row = rows.next()?;
        if rows.next().is_some() {
            return None;
        }
        let field = row.next()?;
        if row.next().is_some() {
            return None;
        }
        let (channel, number) = field.split_once('=')?;
        let index = channel
            .strip_prefix(kind)?
            .strip_prefix('(')?
            .strip_suffix(')')?;
        if index.is_empty() || !index.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        number
            .strip_suffix(unit)?
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.0)
    }
    let amps = value(adc, "VDD_CORE_A", "current", 'A')?;
    let volts = value(adc, "VDD_CORE_V", "volt", 'V')?;
    let watts = amps * volts;
    (volts > 0.0 && watts.is_finite()).then_some(watts)
}

async fn read_command(command: &mut Command, timeout: Duration) -> Option<f64> {
    // Cancelar mata al hijo; una lectura fallida nunca reutiliza datos anteriores.
    command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(timeout, command.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    core_power(std::str::from_utf8(&output.stdout).ok()?)
}

pub async fn read_core_power() -> Option<f64> {
    read_command(
        Command::new("/usr/bin/vcgencmd").arg("pmic_read_adc"),
        READ_TIMEOUT,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADC: &str = " 3V3_SYS_A current(1)=0.04879650A\n  VDD_CORE_A current(7)=0.90193000A\n VDD_CORE_V volt(15)=0.84615310V\n EXT5V_V volt(24)=5.12416000V\n";

    #[test]
    fn reads_only_the_core_rail_from_real_pi5_output() {
        assert!((core_power(ADC).unwrap() - 0.90193 * 0.8461531).abs() < 1e-12);
        assert_eq!(core_power(&ADC.replace("0.90193000A", "0A")), Some(0.0));
        assert_eq!(core_power("EXT5V_V volt(24)=5V"), None);
        assert_eq!(
            core_power(&(ADC.to_owned() + "VDD_CORE_A current(7)=1A")),
            None
        );
    }

    #[test]
    fn rejects_missing_invalid_and_non_finite_readings() {
        for bad in ["NaN", "inf", "-1", "1V", "", "1e309"] {
            assert_eq!(core_power(&ADC.replace("0.90193000", bad)), None, "{bad}");
        }
        for bad in ["0", "NaN", "-1", "inf"] {
            assert_eq!(core_power(&ADC.replace("0.84615310", bad)), None, "{bad}");
        }
        assert_eq!(core_power(&ADC.replace("VDD_CORE_V", "OTHER_V")), None);
        assert_eq!(core_power(&ADC.replace("current(7)", "volt(7)")), None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn command_errors_and_timeouts_return_no_reading() {
        let mut good = Command::new("/bin/sh");
        good.arg("-c")
            .arg("printf '%s' \"$1\"")
            .arg("test")
            .arg(ADC);
        assert!(
            read_command(&mut good, Duration::from_secs(2))
                .await
                .is_some()
        );
        let mut failed = Command::new("/bin/sh");
        failed
            .arg("-c")
            .arg("printf '%s' \"$1\"; exit 1")
            .arg("test")
            .arg(ADC);
        assert_eq!(
            read_command(&mut failed, Duration::from_secs(2)).await,
            None
        );
        let mut hung = Command::new("/bin/sh");
        hung.arg("-c").arg("exec sleep 10");
        let start = std::time::Instant::now();
        assert_eq!(
            read_command(&mut hung, Duration::from_millis(50)).await,
            None
        );
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(
            read_command(&mut Command::new("/nonexistent/vcgencmd"), READ_TIMEOUT).await,
            None
        );
    }

    #[test]
    fn missing_device_tree_disables_pmic() {
        assert!(!has_pmic_adc(Path::new("/nonexistent/hwdash")));
    }
}
