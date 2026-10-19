//! `/ws`: STOMP over WebSocket, after `WebSocketConfig` and its interceptors.

pub mod frame_sink;
pub mod jwt_channel_interceptor;
pub mod jwt_handshake_interceptor;
pub mod simple_broker;
pub mod spectator_subscription_registry;
pub mod stomp_session;
pub mod web_socket_config;
