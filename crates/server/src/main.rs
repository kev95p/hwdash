//! hwdash-server: corre en la Orange Pi. Consulta el equipo de origen,
//! guarda el historial en memoria y sirve, bajo el mismo origen, el frontend
//! compilado y las métricas (`/api/state`, `/api/stream`).

mod collector;
mod config;
mod source;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderValue, StatusCode, header},
    response::{
        IntoResponse,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use clap::Parser;
use collector::Hub;
use config::{Config, MockScenario, SourceConfig};
use futures_util::{StreamExt, stream};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio_stream::wrappers::BroadcastStream;
use tower_http::{
    services::{ServeDir, ServeFile},
    set_header::SetResponseHeaderLayer,
};

/// Compilación (commit) con que se generó el binario; `dev` fuera de
/// `scripts/build-release.sh`.
pub const BUILD: &str = match option_env!("HWDASH_BUILD") {
    Some(b) => b,
    None => "dev",
};

#[derive(Parser, Debug)]
#[command(version, about = "Servicio del dashboard hwdash")]
struct Args {
    /// Fichero TOML de configuración.
    #[arg(long, short, env = "HWDASH_CONFIG")]
    config: Option<PathBuf>,

    /// Sobreescribe `listen`.
    #[arg(long, env = "HWDASH_LISTEN")]
    listen: Option<SocketAddr>,

    /// Sobreescribe `static_dir`.
    #[arg(long, env = "HWDASH_STATIC_DIR")]
    static_dir: Option<PathBuf>,

    /// Usa un agente como origen (p. ej. 192.168.1.50:9123).
    #[arg(long, env = "HWDASH_SOURCE_URL", conflicts_with = "mock")]
    source_url: Option<String>,

    /// Token del agente (con --source-url).
    #[arg(long, env = "HWDASH_SOURCE_TOKEN", hide_env_values = true)]
    source_token: Option<String>,

    /// Usa datos simulados con el escenario indicado.
    #[arg(long, env = "HWDASH_MOCK", value_enum, num_args = 0..=1, default_missing_value = "full")]
    mock: Option<MockScenario>,
}

fn load_config(args: &Args) -> Result<Config, String> {
    let mut cfg = match &args.config {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .map_err(|e| format!("no se pudo leer {}: {e}", path.display()))?;
            toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => Config::default(),
    };
    if let Some(l) = args.listen {
        cfg.listen = l;
    }
    if let Some(d) = &args.static_dir {
        cfg.static_dir = d.clone();
    }
    if let Some(url) = &args.source_url {
        cfg.source = Some(SourceConfig::Agent {
            url: url.clone(),
            token: None,
            token_env: None,
        });
        cfg.sources.clear();
    }
    // El token puede venir de un EnvironmentFile con permisos 0600 en lugar
    // del TOML, que es legible por todos. HWDASH_SOURCE_TOKEN es para un solo
    // equipo: se aplica a `[source]` o al primer agente sin token propio. Con
    // varios equipos, usa `token_env` en cada uno.
    if let Some(t) = &args.source_token {
        let target = cfg
            .source
            .iter_mut()
            .chain(cfg.sources.iter_mut())
            .find(|s| {
                matches!(
                    s,
                    SourceConfig::Agent {
                        token: None,
                        token_env: None,
                        ..
                    }
                )
            });
        if let Some(SourceConfig::Agent { token, .. }) = target {
            *token = Some(t.clone());
        }
    }
    if let Some(scenario) = args.mock {
        cfg.source = Some(SourceConfig::Mock { scenario });
        cfg.sources.clear();
    }
    cfg.validate()?;
    Ok(cfg)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let args = Args::parse();
    let cfg = match load_config(&args) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("configuración inválida: {e}");
            std::process::exit(2);
        }
    };

    let sources: Vec<source::Source> = cfg
        .sources
        .iter()
        .map(|s| source::Source::from_config(s, Duration::from_millis(cfg.timeout_ms)))
        .collect();
    for (i, s) in sources.iter().enumerate() {
        let (kind, label) = s.describe();
        tracing::info!("origen {i}: {kind} ({label})");
    }
    tracing::info!(
        "{} equipo(s); intervalo {} ms, timeout {} ms, rotación {}",
        sources.len(),
        cfg.interval_ms,
        cfg.timeout_ms,
        if cfg.rotate_seconds > 0 {
            format!("cada {} s", cfg.rotate_seconds)
        } else {
            "desactivada".into()
        }
    );

    let hub = Hub::new(&cfg, &sources);
    let hub_for_shutdown = hub.clone();
    for (c, s) in hub.collectors.iter().zip(sources) {
        tokio::spawn(c.clone().run(s));
    }

    let index = cfg.static_dir.join("index.html");
    if !index.exists() {
        tracing::warn!(
            "no existe {}; compila el frontend (npm run build en web/)",
            index.display()
        );
    }
    let static_files = ServeDir::new(&cfg.static_dir).fallback(ServeFile::new(index));

    let api = Router::new()
        .route("/api/state", get(get_state))
        .route("/api/stream", get(get_stream))
        .route("/api/health", get(|| async { "ok" }))
        .route(
            "/api/screen/off",
            post(|s: State<Arc<Hub>>| set_screen(s, false)),
        )
        .route(
            "/api/screen/on",
            post(|s: State<Arc<Hub>>| set_screen(s, true)),
        )
        .route("/api/screen/events", get(get_screen_events))
        .route(
            "/api/sources/{id}/containers/{name}",
            get(get_container_history),
        )
        .route(
            "/api/sources/{id}/frigate/{camera}/latest.jpg",
            get(get_camera_image),
        )
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .with_state(hub);

    let app = api.fallback_service(static_files);

    let listener = tokio::net::TcpListener::bind(cfg.listen)
        .await
        .unwrap_or_else(|e| panic!("no se pudo escuchar en {}: {e}", cfg.listen));
    tracing::info!(
        "hwdash-server {}+{BUILD}: dashboard en http://{}",
        env!("CARGO_PKG_VERSION"),
        cfg.listen
    );
    axum::serve(listener, app)
        .with_graceful_shutdown({
            let hub = hub_for_shutdown.clone();
            async move {
                shutdown_signal().await;
                hub.shutdown.send_replace(true);
            }
        })
        .await
        .unwrap();
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut term =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}

/// Encender o apagar la pantalla. Sólo POST y el servidor sólo escucha en
/// localhost: lo usan el botón del dashboard y `screen-daemon`.
async fn set_screen(State(hub): State<Arc<Hub>>, on: bool) -> &'static str {
    if hub.screen.send_replace(on) != on {
        tracing::info!("pantalla {}", if on { "encendida" } else { "apagada" });
    }
    if on { "on" } else { "off" }
}

/// SSE para `screen-daemon`: el estado actual y cada cambio (`on`/`off`).
async fn get_screen_events(State(hub): State<Arc<Hub>>) -> impl IntoResponse {
    let rx = hub.screen.subscribe();
    let states = tokio_stream::wrappers::WatchStream::new(rx)
        .map(|on| Ok::<_, Infallible>(Event::default().data(if on { "on" } else { "off" })));
    let mut down = hub.shutdown.subscribe();
    let states = states.take_until(async move {
        let _ = down.wait_for(|d| *d).await;
    });
    Sse::new(states).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

/// Historial de un contenedor de un equipo (para la vista de detalle).
async fn get_container_history(
    State(hub): State<Arc<Hub>>,
    Path((id, name)): Path<(usize, String)>,
) -> axum::response::Response {
    let Some(c) = hub.collector(id) else {
        return (StatusCode::NOT_FOUND, "equipo desconocido").into_response();
    };
    match c.container_history(&name).await {
        Some(h) => Json(h).into_response(),
        None => (StatusCode::NOT_FOUND, "contenedor desconocido").into_response(),
    }
}

/// Última imagen de una cámara de Frigate, pedida al agente del equipo.
async fn get_camera_image(
    State(hub): State<Arc<Hub>>,
    Path((id, camera)): Path<(usize, String)>,
) -> axum::response::Response {
    if !source::valid_camera(&camera) {
        return (StatusCode::BAD_REQUEST, "nombre de cámara inválido").into_response();
    }
    let Some(f) = hub.cameras.get(id) else {
        return (StatusCode::NOT_FOUND, "equipo desconocido").into_response();
    };
    match f.latest(&camera).await {
        Ok((ct, body)) => ([(header::CONTENT_TYPE, ct)], body).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, e).into_response(),
    }
}

async fn get_state(State(c): State<Arc<Hub>>) -> impl IntoResponse {
    Json(c.snapshot().await)
}

/// SSE: primero un evento `snapshot` con todos los equipos (historial
/// incluido), después un evento `update` por cada tick de cada equipo (con su
/// `id`). EventSource reconecta solo si el servicio se reinicia.
async fn get_stream(State(c): State<Arc<Hub>>) -> impl IntoResponse {
    // Suscribirse antes de tomar el snapshot para no perder ticks; el cliente
    // descarta los puntos repetidos por `t_ms`.
    let rx = c.subscribe();
    let snapshot = c.snapshot().await;
    let first = stream::once(async move {
        Ok::<_, Infallible>(
            Event::default()
                .event("snapshot")
                .json_data(snapshot)
                .unwrap(),
        )
    });
    let updates = BroadcastStream::new(rx).filter_map(|msg| async move {
        // Un cliente lento que pierde mensajes simplemente se salta ticks.
        let u = msg.ok()?;
        Some(Ok::<_, Infallible>(
            Event::default().event("update").json_data(&*u).unwrap(),
        ))
    });
    let mut down = c.shutdown.subscribe();
    let events = first.chain(updates).take_until(async move {
        let _ = down.wait_for(|d| *d).await;
    });
    Sse::new(events).keep_alive(KeepAlive::new().interval(Duration::from_secs(10)))
}
