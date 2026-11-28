use serde::Deserialize;
use std::net::SocketAddr;
use std::path::PathBuf;

/// Configuración del servicio. Se lee de un TOML (por defecto
/// `/etc/hwdash/server.toml` en la Pi) y se puede sobreescribir por CLI o
/// variables de entorno, así que cambiar el equipo de origen no requiere
/// recompilar: basta con editar el fichero y `systemctl restart hwdash-server`.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Por defecto sólo localhost: el kiosco corre en la misma Pi.
    pub listen: SocketAddr,
    /// Carpeta con el frontend compilado (`web/dist`).
    pub static_dir: PathBuf,
    /// Periodo entre peticiones al equipo de origen.
    pub interval_ms: u64,
    /// Tiempo máximo de cada petición (conexión + respuesta).
    pub timeout_ms: u64,
    /// Sin una muestra válida durante este tiempo => «Equipo desconectado».
    pub stale_after_ms: u64,
    /// Historial que se guarda en memoria (máximo que se puede ver en los
    /// gráficos: la pantalla deja elegir 1, 5 o 15 min dentro de esto).
    pub history_seconds: u64,
    /// Con varios equipos, pasar al siguiente cada N segundos. 0 = sólo al
    /// tocar la pantalla.
    pub rotate_seconds: u64,
    /// Un único equipo (forma original de la configuración).
    pub source: Option<SourceConfig>,
    /// Varios equipos (`[[sources]]`). Tras `validate()` contiene todos, con
    /// `source` (si lo hay) en primer lugar; el orden es el de la pantalla.
    pub sources: Vec<SourceConfig>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            listen: "127.0.0.1:8080".parse().unwrap(),
            static_dir: PathBuf::from("web/dist"),
            interval_ms: 1000,
            timeout_ms: 800,
            stale_after_ms: 3000,
            history_seconds: 900,
            rotate_seconds: 0,
            source: None,
            sources: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum SourceConfig {
    /// Un hwdash-agent (o cualquier servicio que hable el formato común).
    Agent {
        /// p. ej. `http://192.168.1.50:9123` (se añade `/v1/sample` si falta).
        url: String,
        #[serde(default)]
        token: Option<String>,
        /// Variable de entorno con el token (p. ej. definida en
        /// `/etc/hwdash/server.env`, 0600), para no dejarlo en el TOML.
        #[serde(default)]
        token_env: Option<String>,
    },
    /// Datos simulados generados en el propio servidor.
    Mock {
        #[serde(default)]
        scenario: MockScenario,
    },
}

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum MockScenario {
    /// PC Windows con Ryzen + RTX: todas las métricas.
    #[default]
    Full,
    /// Sin LHM ni NVML: faltan temperatura/potencia de CPU, potencia de GPU y VRAM usada.
    Partial,
    /// Mac con Apple Silicon: memoria unificada, sin VRAM separada.
    Unified,
    /// Como `full`, pero el equipo deja de responder 10 s de cada 30 s.
    Flaky,
    /// Rota cada 15 s: full → partial → unified → desconectado.
    Cycle,
    /// PC con avisos: CPU 88 °C, GPU 92 °C y disco al 96 % (para ver la torre
    /// con temperaturas altas y disco casi lleno).
    Alerts,
    /// Servidor Linux con contenedores Docker y Frigate (vista «Servidor»):
    /// 13 contenedores, uno alterna a «unhealthy» cada 20 s.
    Server,
    /// Router GL.iNet con clientes de red local y consumo por dispositivo.
    Router,
}

impl Config {
    pub fn validate(&mut self) -> Result<(), String> {
        self.validate_with(|k| std::env::var(k).ok())
    }

    pub fn validate_with(&mut self, env: impl Fn(&str) -> Option<String>) -> Result<(), String> {
        if self.interval_ms < 200 {
            return Err("interval_ms debe ser >= 200".into());
        }
        if self.timeout_ms == 0 {
            return Err("timeout_ms debe ser > 0".into());
        }
        if self.timeout_ms > self.interval_ms {
            tracing::warn!(
                "timeout_ms ({}) > interval_ms ({}): con el equipo caído las lecturas se espaciarán hasta timeout_ms",
                self.timeout_ms,
                self.interval_ms
            );
        }
        if self.stale_after_ms < self.interval_ms {
            return Err("stale_after_ms debe ser >= interval_ms".into());
        }
        if let Some(first) = self.source.take() {
            self.sources.insert(0, first);
        }
        if self.sources.is_empty() {
            self.sources.push(SourceConfig::Mock {
                scenario: MockScenario::Full,
            });
        }
        for src in &mut self.sources {
            if let SourceConfig::Agent {
                url,
                token,
                token_env,
            } = src
            {
                *url = normalize_agent_url(url)?;
                if let Some(var) = token_env.as_deref() {
                    // Variable inexistente: casi siempre una errata. Vacía: la
                    // plantilla recién instalada; se sigue sin token.
                    let value = env(var).ok_or_else(|| {
                        format!("{url}: la variable {var} (token_env) no está definida")
                    })?;
                    let value = value.trim();
                    if value.is_empty() {
                        tracing::warn!("{url}: {var} está vacía; se consulta sin token");
                    } else {
                        *token = Some(value.to_string());
                    }
                }
            }
        }
        Ok(())
    }
}

/// Acepta `192.168.1.50:9123`, `http://192.168.1.50:9123` o la URL completa.
pub fn normalize_agent_url(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("source.url está vacío".into());
    }
    let with_scheme = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("http://{raw}")
    };
    let url = reqwest::Url::parse(&with_scheme)
        .map_err(|e| format!("source.url inválida ({raw}): {e}"))?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(format!("source.url debe ser http(s): {raw}"));
    }
    let mut url = url;
    if url.path() == "/" || url.path().is_empty() {
        url.set_path("/v1/sample");
    }
    Ok(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_agent_config() {
        let mut c: Config = toml::from_str(
            r#"
            interval_ms = 1000
            [source]
            kind = "agent"
            url = "192.168.1.50:9123"
            "#,
        )
        .unwrap();
        c.validate().unwrap();
        let [SourceConfig::Agent { url, token, .. }] = c.sources.as_slice() else {
            panic!()
        };
        assert_eq!(url, "http://192.168.1.50:9123/v1/sample");
        assert!(token.is_none());
        assert_eq!(c.listen.to_string(), "127.0.0.1:8080");
    }

    #[test]
    fn parses_mock_config() {
        let mut c: Config =
            toml::from_str("[source]\nkind = \"mock\"\nscenario = \"cycle\"\n").unwrap();
        c.validate().unwrap();
        assert!(matches!(
            c.sources.as_slice(),
            [SourceConfig::Mock {
                scenario: MockScenario::Cycle
            }]
        ));
    }

    #[test]
    fn several_sources_with_tokens_from_env() {
        let mut c: Config = toml::from_str(
            r#"
            rotate_seconds = 20
            [[sources]]
            kind = "agent"
            url = "10.0.0.2:9123"
            token_env = "TOKEN_PC"
            [[sources]]
            kind = "agent"
            url = "10.0.0.3:9123"
            token = "literal"
            [[sources]]
            kind = "mock"
            "#,
        )
        .unwrap();
        c.validate_with(|k| (k == "TOKEN_PC").then(|| " secreto \n".into()))
            .unwrap();
        assert_eq!(c.rotate_seconds, 20);
        assert_eq!(c.sources.len(), 3);
        let SourceConfig::Agent { token, .. } = &c.sources[0] else {
            panic!()
        };
        assert_eq!(token.as_deref(), Some("secreto"));
        let SourceConfig::Agent { token, .. } = &c.sources[1] else {
            panic!()
        };
        assert_eq!(token.as_deref(), Some("literal"));
    }

    #[test]
    fn missing_token_env_is_an_error_and_empty_means_mock() {
        let mut c: Config = toml::from_str(
            "[[sources]]\nkind = \"agent\"\nurl = \"pc:9123\"\ntoken_env = \"NO_EXISTE\"\n",
        )
        .unwrap();
        assert!(c.validate_with(|_| None).unwrap_err().contains("NO_EXISTE"));

        let mut c: Config = toml::from_str(
            "[[sources]]\nkind = \"agent\"\nurl = \"pc:9123\"\ntoken_env = \"VACIA\"\n",
        )
        .unwrap();
        c.validate_with(|_| Some("  ".into())).unwrap();
        assert!(matches!(
            &c.sources[0],
            SourceConfig::Agent { token: None, .. }
        ));

        let mut c = Config::default();
        c.validate_with(|_| None).unwrap();
        assert!(matches!(c.sources.as_slice(), [SourceConfig::Mock { .. }]));
    }

    #[test]
    fn rejects_typos() {
        assert!(toml::from_str::<Config>("intervl_ms = 5").is_err());
    }

    #[test]
    fn keeps_explicit_path() {
        assert_eq!(
            normalize_agent_url("http://pc:9123/v1/sample").unwrap(),
            "http://pc:9123/v1/sample"
        );
        assert!(normalize_agent_url("ftp://pc").is_err());
    }
}
