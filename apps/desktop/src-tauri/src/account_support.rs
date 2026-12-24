//! Account side of the support tickets (CORE-003): the only place the ticket queue meets the account host.

use std::path::Path;
use std::sync::Arc;

use tauri::Manager;

use crate::account_supabase::{FunctionError, SupabaseAuth};
use crate::intake;
use crate::support::{self, Account, CallError, Reply};

impl Account for SupabaseAuth {
    fn user_id(&self) -> Option<String> {
        SupabaseAuth::user_id(self)
    }
    fn has_stored_session(&self) -> bool {
        SupabaseAuth::has_stored_session(self)
    }
    fn call(&self, user: &str, body: &[u8]) -> Result<Reply, CallError> {
        match self.function("support-ticket", user, body) {
            Ok(reply) => Ok(Reply {
                status: reply.status,
                body: reply.body,
                retry_after: reply.retry_after,
            }),
            Err(FunctionError::SignedOut) => Err(CallError::SignedOut),
            Err(FunctionError::Unavailable) => Err(CallError::Unavailable),
        }
    }
}

/// Starts the ticket queue. `SupabaseAuth` must already be managed by `app`.
pub(crate) fn init(app: &tauri::App, settings_dir: &Path, runtime: Arc<intake::Runtime>) {
    let auth = app.state::<SupabaseAuth>().inner().clone();
    let tickets = support::init(app, settings_dir, Arc::new(auth.clone()), runtime);
    auth.on_sign_out(move || tickets.purge());
}
