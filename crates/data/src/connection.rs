use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};

use crate::error::{DataError, DataResult};

/// Java's Hikari default. Session creation sends about ten reads at once, and from the US host
/// each one waits a 190 ms round trip, so a smaller pool turns them back into a queue. An idle
/// connection costs the game host tens of kilobytes.
const MAX_CONNECTIONS: u32 = 10;

/// A parsed `jdbc:postgresql://host:port/database?key=value` URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JdbcUrl {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub params: Vec<(String, String)>,
}

impl JdbcUrl {
    /// Accepts the JDBC form and, for convenience, the plain `postgresql://` and `postgres://`
    /// forms.
    pub fn parse(url: &str) -> DataResult<Self> {
        let trimmed = url.trim();
        let rest = trimmed.strip_prefix("jdbc:").unwrap_or(trimmed);
        let rest = rest
            .strip_prefix("postgresql://")
            .or_else(|| rest.strip_prefix("postgres://"))
            .ok_or_else(|| DataError::Config(format!("unsupported database url: {trimmed}")))?;

        let (authority_and_path, query) = match rest.split_once('?') {
            Some((head, query)) => (head, Some(query)),
            None => (rest, None),
        };
        let (authority, database) = match authority_and_path.split_once('/') {
            Some((authority, database)) => (authority, database),
            None => (authority_and_path, ""),
        };
        // user:password@host form is not used by the Java configuration but is harmless.
        let host_port = authority.rsplit_once('@').map_or(authority, |(_, hp)| hp);

        let (host, port) = if let Some(stripped) = host_port.strip_prefix('[') {
            let (host, after) = stripped
                .split_once(']')
                .ok_or_else(|| DataError::Config(format!("bad IPv6 host in: {trimmed}")))?;
            (host.to_string(), after.strip_prefix(':'))
        } else {
            match host_port.rsplit_once(':') {
                Some((host, port)) => (host.to_string(), Some(port)),
                None => (host_port.to_string(), None),
            }
        };
        let port = match port {
            Some(text) if !text.is_empty() => text
                .parse::<u16>()
                .map_err(|_| DataError::Config(format!("bad port '{text}' in: {trimmed}")))?,
            _ => 5432,
        };
        let host = if host.is_empty() {
            "localhost".to_string()
        } else {
            host
        };
        // JDBC defaults the database name to the user name; we have no user here, so require it.
        if database.is_empty() {
            return Err(DataError::Config(format!(
                "database name missing in: {trimmed}"
            )));
        }

        let params = query
            .map(|query| {
                query
                    .split('&')
                    .filter(|pair| !pair.is_empty())
                    .map(|pair| match pair.split_once('=') {
                        Some((key, value)) => (key.to_string(), value.to_string()),
                        None => (pair.to_string(), String::new()),
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(Self {
            host,
            port,
            database: database.to_string(),
            params,
        })
    }

    fn param(&self, key: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    pub fn connect_options(&self, user: &str, password: &str) -> PgConnectOptions {
        let user = if user.is_empty() {
            self.param("user").unwrap_or_default()
        } else {
            user
        };
        let password = if password.is_empty() {
            self.param("password").unwrap_or_default()
        } else {
            password
        };
        let mut options = PgConnectOptions::new()
            .host(&self.host)
            .port(self.port)
            .database(&self.database)
            .username(user)
            .password(password);
        if let Some(mode) = self.param("sslmode") {
            options = options.ssl_mode(match mode {
                "disable" => PgSslMode::Disable,
                "allow" => PgSslMode::Allow,
                "prefer" => PgSslMode::Prefer,
                "require" => PgSslMode::Require,
                "verify-ca" => PgSslMode::VerifyCa,
                "verify-full" => PgSslMode::VerifyFull,
                _ => PgSslMode::Prefer,
            });
        }
        options
    }
}

/// Opens the pool from `DATABASE_URL` (JDBC form), `DATABASE_USER` and `DATABASE_PW`.
pub async fn connect(url: &str, user: &str, password: &str) -> DataResult<PgPool> {
    let options = JdbcUrl::parse(url)?.connect_options(user, password);
    let pool = PgPoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .acquire_timeout(Duration::from_secs(30))
        .connect_with(options)
        .await?;
    Ok(pool)
}

/// A pool that opens its first connection on first use, as Hikari does when nothing touches the
/// datasource at startup. The server comes up, serves `/healthcheck`, and reports the database
/// down on `/actuator/health` until it is reachable; every query fails with the pool's error in
/// the meantime and the caller logs it.
pub fn connect_lazy(url: &str, user: &str, password: &str) -> DataResult<PgPool> {
    let options = JdbcUrl::parse(url)?.connect_options(user, password);
    Ok(PgPoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .acquire_timeout(Duration::from_secs(30))
        .connect_lazy_with(options))
}

pub async fn connect_from_env() -> DataResult<PgPool> {
    let var = |name: &str| {
        std::env::var(name).map_err(|_| DataError::Config(format!("{name} is not set")))
    };
    connect(
        &var("DATABASE_URL")?,
        &var("DATABASE_USER")?,
        &var("DATABASE_PW")?,
    )
    .await
}

/// The datasource health check behind `/actuator/health` (Spring's `DataSourceHealthIndicator`
/// runs a validation query the same way).
pub async fn is_valid(pool: &PgPool) -> bool {
    sqlx::query("SELECT 1").execute(pool).await.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jdbc_url() {
        let url = JdbcUrl::parse("jdbc:postgresql://db.example.com:6543/wordonline").unwrap();
        assert_eq!(url.host, "db.example.com");
        assert_eq!(url.port, 6543);
        assert_eq!(url.database, "wordonline");
        assert!(url.params.is_empty());
    }

    #[test]
    fn defaults_port_and_reads_query() {
        let url = JdbcUrl::parse("jdbc:postgresql://localhost/game?sslmode=require&x").unwrap();
        assert_eq!(url.port, 5432);
        assert_eq!(url.param("sslmode"), Some("require"));
        assert_eq!(url.param("x"), Some(""));
    }

    #[test]
    fn parses_ipv6_and_plain_scheme() {
        let url = JdbcUrl::parse("postgres://[::1]:5433/g").unwrap();
        assert_eq!(url.host, "::1");
        assert_eq!(url.port, 5433);
    }

    #[test]
    fn rejects_bad_urls() {
        assert!(JdbcUrl::parse("mysql://h/db").is_err());
        assert!(JdbcUrl::parse("jdbc:postgresql://h:abc/db").is_err());
        assert!(JdbcUrl::parse("jdbc:postgresql://h:5432").is_err());
    }
}
