//! Port of `J/local/LocalInit.java`.

use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::local_startup_exception::LocalStartupException;

pub const MINIMUM_TOKEN_HEX_LENGTH: usize = 64;

/// The `init` line, the first line the client writes to stdin:
/// `{"type":"init","token":"<hex>","dataDir":"<absolute path>","staticDataPath":"<absolute path>"}`.
///
/// The token travels over stdin rather than as an argument so other users of the machine cannot
/// read it from the process list. It is the only credential this server accepts.
///
/// - `token`: at least 32 random bytes as hex; the bearer token for HTTP, the WebSocket
///   handshake and STOMP CONNECT
/// - `data_dir`: directory the server may write to; logs go under `logs/`
/// - `static_data_path`: the static data JSON loaded into the in-memory database
#[derive(Clone, PartialEq, Eq)]
pub struct LocalInit {
    pub token: String,
    pub data_dir: PathBuf,
    pub static_data_path: PathBuf,
}

// The token must never reach a log line through a derived Debug.
impl std::fmt::Debug for LocalInit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "LocalInit[dataDir={}, staticDataPath={}]",
            self.data_dir.display(),
            self.static_data_path.display()
        )
    }
}

impl LocalInit {
    pub fn log_directory(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    /// Where temporary files go instead of the user's temp folder.
    pub fn temporary_directory(&self) -> PathBuf {
        self.data_dir.join("tmp")
    }

    /// `None` is stdin closing before the first line.
    pub fn parse(line: Option<&str>) -> Result<LocalInit, LocalStartupException> {
        let Some(line) = line else {
            return Err(LocalStartupException::new(
                "stdin closed before the init line arrived",
            ));
        };
        let node: Value = serde_json::from_str(line)
            .map_err(|_| LocalStartupException::new("the first stdin line is not JSON"))?;
        if !node.is_object() || node.get("type").and_then(Value::as_str) != Some("init") {
            return Err(LocalStartupException::new(
                "the first stdin line must be {\"type\":\"init\",...}",
            ));
        }

        let token = text(&node, "token");
        if token.len() < MINIMUM_TOKEN_HEX_LENGTH
            || !token.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(LocalStartupException::new(format!(
                "init token must be at least 32 bytes of hex ({MINIMUM_TOKEN_HEX_LENGTH} hex characters)"
            )));
        }

        let data_dir = absolute_path(&node, "dataDir")?;
        let static_data_path = absolute_path(&node, "staticDataPath")?;
        if !static_data_path.is_file() {
            return Err(LocalStartupException::new(format!(
                "staticDataPath does not exist: {}",
                static_data_path.display()
            )));
        }
        Ok(LocalInit {
            token: token.to_string(),
            data_dir,
            static_data_path,
        })
    }
}

fn text<'a>(node: &'a Value, field: &str) -> &'a str {
    node.get(field).and_then(Value::as_str).unwrap_or("")
}

fn absolute_path(node: &Value, field: &str) -> Result<PathBuf, LocalStartupException> {
    let value = text(node, field);
    if value.trim().is_empty() {
        return Err(LocalStartupException::new(format!(
            "init is missing {field}"
        )));
    }
    let path = Path::new(value);
    if !path.is_absolute() {
        return Err(LocalStartupException::new(format!(
            "{field} must be an absolute path: {value}"
        )));
    }
    Ok(normalize(path))
}

// `Path.normalize`: drops `.` and folds `name/..`, without touching the file system.
fn normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push(component);
                }
            }
            other => normalized.push(other),
        }
    }
    normalized
}

#[cfg(test)]
mod tests {
    //! `LocalInitTest`.

    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn line(token: &str, data_dir: &str, static_data_path: &str) -> String {
        serde_json::json!({
            "type": "init",
            "token": token,
            "dataDir": data_dir,
            "staticDataPath": static_data_path,
        })
        .to_string()
    }

    fn directory(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("ac-local-init-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn parses_the_init_line() {
        let directory = directory("parses");
        let static_data = directory.join("static.json");
        std::fs::write(&static_data, "{}").unwrap();

        let init = LocalInit::parse(Some(&line(
            TOKEN,
            directory.to_str().unwrap(),
            static_data.to_str().unwrap(),
        )))
        .unwrap();

        assert_eq!(init.token, TOKEN);
        assert_eq!(init.log_directory(), directory.join("logs"));
        assert_eq!(init.static_data_path, static_data);
        assert!(!format!("{init:?}").contains(TOKEN));
    }

    #[test]
    fn refuses_a_short_or_non_hex_token() {
        let directory = directory("token");
        let static_data = directory.join("static.json");
        std::fs::write(&static_data, "{}").unwrap();
        let data_dir = directory.to_str().unwrap();
        let static_data = static_data.to_str().unwrap();

        let short = LocalInit::parse(Some(&line("abcd", data_dir, static_data))).unwrap_err();
        assert!(short.0.contains("32 bytes"), "{short}");
        let not_hex =
            LocalInit::parse(Some(&line(&"z".repeat(64), data_dir, static_data))).unwrap_err();
        assert!(not_hex.0.contains("32 bytes"), "{not_hex}");
    }

    #[test]
    fn refuses_relative_paths_and_missing_files() {
        let directory = directory("paths");
        let missing = directory.join("x");
        let missing = missing.to_str().unwrap();

        let relative = LocalInit::parse(Some(&line(TOKEN, "relative", missing))).unwrap_err();
        assert!(
            relative.0.contains("dataDir must be an absolute path"),
            "{relative}"
        );
        let absent =
            LocalInit::parse(Some(&line(TOKEN, directory.to_str().unwrap(), missing))).unwrap_err();
        assert!(
            absent.0.contains("staticDataPath does not exist"),
            "{absent}"
        );
    }

    #[test]
    fn refuses_anything_but_an_init_line() {
        assert!(
            LocalInit::parse(None)
                .unwrap_err()
                .0
                .contains("stdin closed")
        );
        assert!(
            LocalInit::parse(Some("hello"))
                .unwrap_err()
                .0
                .contains("not JSON")
        );
        assert!(
            LocalInit::parse(Some("{\"type\":\"shutdown\"}"))
                .unwrap_err()
                .0
                .contains("type\":\"init")
        );
    }
}
