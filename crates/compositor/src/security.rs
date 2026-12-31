use std::sync::Arc;

use smithay::reexports::wayland_server::Client;
use smithay::wayland::security_context::{
    SecurityContext, SecurityContextHandler, SecurityContextListenerSource,
};

use crate::state::{ClientState, State};

pub fn pid_of(client: &Client) -> Option<i32> {
    client.get_data::<ClientState>()?.pid
}

pub fn unsandboxed(client: &Client) -> bool {
    client
        .get_data::<ClientState>()
        .is_none_or(|data| !data.sandboxed)
}

impl SecurityContextHandler for State {
    fn context_created(&mut self, source: SecurityContextListenerSource, context: SecurityContext) {
        tracing::info!(
            engine = context.sandbox_engine.as_deref().unwrap_or_default(),
            app = context.app_id.as_deref().unwrap_or_default(),
            "sandboxed clients accepted"
        );
        let inserted = self.loop_handle.insert_source(source, |stream, _, state| {
            let data = Arc::new(ClientState::new(&stream, true));
            if let Err(error) = state.display_handle.insert_client(stream, data) {
                tracing::warn!(%error, "sandboxed client insert failed");
            }
        });
        if let Err(error) = inserted {
            tracing::warn!(%error, "security context listener failed");
        }
    }
}
