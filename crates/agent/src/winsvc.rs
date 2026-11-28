//! Integración con el administrador de servicios de Windows (SCM).
//!
//! El servicio corre como LocalSystem en la sesión 0: arranca al encender el
//! equipo, sin inicio de sesión, y el SCM lo reinicia si falla (ver
//! `deploy/windows/install-agent.ps1`). NVML funciona en este contexto.

use crate::Args;
use std::ffi::OsString;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use windows_service::service::{
    ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::{define_windows_service, service_dispatcher};

pub const SERVICE_NAME: &str = "hwdash-agent";

static ARGS: OnceLock<Args> = OnceLock::new();

define_windows_service!(ffi_service_main, service_main);

pub fn run(args: Args) {
    let _ = ARGS.set(args);
    if let Err(e) = service_dispatcher::start(SERVICE_NAME, ffi_service_main) {
        eprintln!(
            "no se pudo iniciar como servicio ({e}). Para ejecutarlo en consola, quita --service."
        );
        std::process::exit(1);
    }
}

fn status(state: ServiceState, exit: ServiceExitCode) -> ServiceStatus {
    ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: if state == ServiceState::Running {
            ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
        } else {
            ServiceControlAccept::empty()
        },
        exit_code: exit,
        checkpoint: 0,
        wait_hint: Duration::from_secs(5),
        process_id: None,
    }
}

fn service_main(_service_args: Vec<OsString>) {
    let Some(args) = ARGS.get().cloned() else {
        return;
    };

    let log = args.log_file.clone().unwrap_or_else(|| {
        let base = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
        std::path::PathBuf::from(base)
            .join("hwdash")
            .join("agent.log")
    });
    crate::init_logging(Some(&log));

    let stop = Arc::new(tokio::sync::Notify::new());
    let stop_handler = stop.clone();
    let handle = match service_control_handler::register(SERVICE_NAME, move |control| match control
    {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            stop_handler.notify_one();
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    }) {
        Ok(h) => h,
        Err(e) => {
            tracing::error!("no se pudo registrar el manejador del servicio: {e}");
            return;
        }
    };

    let _ = handle.set_service_status(status(ServiceState::Running, ServiceExitCode::Win32(0)));

    let result = crate::runtime().block_on(crate::run(args, async move { stop.notified().await }));

    // Un código de salida distinto de 0 hace que el SCM aplique las acciones
    // de recuperación (reinicio) configuradas con `sc.exe failure`.
    let exit = match result {
        Ok(()) => ServiceExitCode::Win32(0),
        Err(e) => {
            tracing::error!("el agente terminó con error: {e}");
            ServiceExitCode::ServiceSpecific(1)
        }
    };
    let _ = handle.set_service_status(status(ServiceState::Stopped, exit));
}
