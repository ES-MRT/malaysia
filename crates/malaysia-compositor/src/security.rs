use std::sync::Arc;

use smithay::reexports::wayland_server::Client;
use smithay::wayland::security_context::{
    SecurityContext, SecurityContextHandler, SecurityContextListenerSource,
};

use crate::state::{ClientState, State};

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
            let data = ClientState {
                sandboxed: true,
                ..ClientState::default()
            };
            if let Err(error) = state.display_handle.insert_client(stream, Arc::new(data)) {
                tracing::warn!(%error, "sandboxed client insert failed");
            }
        });
        if let Err(error) = inserted {
            tracing::warn!(%error, "security context listener failed");
        }
    }
}
