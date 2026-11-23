//! `ac-game-server`: the HTTP, WebSocket and management servers of the ArcaneCasters game
//! server. See AGENTS.md for the porting rules.

pub mod alert;
pub mod app_state;
pub mod auth;
pub mod balance;
pub mod bot;
pub mod config;
pub mod debug;
pub mod deck;
pub mod exception;
pub mod game;
pub mod game_server;
pub mod lobby;
pub mod local;
pub mod management;
pub mod playground;
pub mod preview;
pub mod router;
pub mod server;
pub mod service;
pub mod session;
pub mod statistic;
pub mod store;
pub mod tutorial;
pub mod websocket;
