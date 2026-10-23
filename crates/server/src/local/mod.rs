//! Port of `J/local/`: the server the desktop client runs as its child process to play bot
//! matches and adventures on the player's machine (root plan, local hosting contracts, sections
//! 1 and 4). Started with `--spring.profiles.active=local`, controlled over stdin and stdout,
//! with no Postgres, account server or lobby.

pub mod custom_battle_controller;
pub mod custom_battle_request;
pub mod custom_battle_service;
pub mod frame_rate_recorder;
pub mod local_database;
pub mod local_init;
pub mod local_launcher;
pub mod local_match_result;
pub mod local_match_stats;
pub mod local_profile_configuration;
pub mod local_protocol;
pub mod local_session_controller;
pub mod local_session_request;
pub mod local_session_service;
pub mod local_startup_exception;
pub mod local_static_data_importer;
pub mod local_statistic_service;
pub mod local_store;
pub mod local_token_jwt_decoder;
pub mod policy_observation;
