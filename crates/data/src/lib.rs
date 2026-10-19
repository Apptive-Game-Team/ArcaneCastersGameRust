//! Every database read and write of the game server (Postgres through `sqlx`).
//!
//! The module layout follows the Java packages: `auth`, `deck`, `game`, `bot`, `server` and
//! `statistic`. Nothing here depends on `ac-sim`; rows come back as plain structs and the
//! caller maps them onto simulation types.
//!
//! Repositories are free functions that take the pool (or a connection, where Java ran several
//! statements inside one transaction). Services that carry state, such as the parameter cache,
//! are structs. Callers that run on a session thread rather than on the async runtime use the
//! `*_blocking` methods, which drive the query on the runtime handle the service was built with.

pub mod auth;
pub mod bot;
pub mod connection;
pub mod deck;
pub mod error;
pub mod game;
pub mod server;
pub mod statistic;

pub use connection::{JdbcUrl, connect, connect_from_env, connect_lazy};
pub use error::{DataError, DataResult};
pub use sqlx::PgPool;
