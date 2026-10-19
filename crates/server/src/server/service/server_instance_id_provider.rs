//! Boot generation of this process.
//!
//! Sessions live only in memory, so a restart drops every one of them without telling anybody.
//! The restarted process comes back on the same domain and port and passes health checks, which
//! leaves the lobby unable to tell "briefly unreachable" from "restarted and lost every session":
//! its match tickets stay stuck in MATCHED. A value generated once per process closes that
//! gap: the lobby stores the id it saw when the session was created and compares it against the
//! id this process publishes, and a mismatch is proof the session is gone.
//!
//! Deliberately not a configuration property. A configured value would survive a restart of
//! the same deployment, which is exactly the case this has to detect.

#[derive(Debug, Clone)]
pub struct ServerInstanceIdProvider {
    instance_id: String,
}

impl Default for ServerInstanceIdProvider {
    fn default() -> Self {
        ServerInstanceIdProvider {
            instance_id: uuid::Uuid::new_v4().to_string(),
        }
    }
}

impl ServerInstanceIdProvider {
    /// The id of the currently running process, constant for its whole lifetime.
    pub fn get_instance_id(&self) -> &str {
        &self.instance_id
    }
}
