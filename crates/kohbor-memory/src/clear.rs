//! MEM-005: clearing memory is separate from deleting raw history.

use crate::{Aggregate, MemoryError, MemoryStore};

pub trait HistoryStore {
    fn delete_all(&mut self) -> Result<(), String>;
}

#[derive(Debug)]
pub struct DeleteHistoryConfirmation(());

impl DeleteHistoryConfirmation {
    /// The only way to obtain a confirmation; call it only from an explicit
    /// user action (never from clear-memory, retention or cleanup paths).
    pub fn explicit_user_request() -> Self {
        DeleteHistoryConfirmation(())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ClearOutcome {
    pub cutoff: u64,
    pub aggregates_cleared: usize,
    pub history_untouched: bool,
}

pub fn clear_memory(
    store: &MemoryStore,
    requested_cutoff: u64,
    aggregates: &mut Vec<Aggregate>,
) -> Result<ClearOutcome, MemoryError> {
    // Durable cutoff first (also deletes the snapshot); on error keep state.
    let cutoff = store.forget(requested_cutoff)?;
    let aggregates_cleared = aggregates.len();
    aggregates.clear();
    // No history store is reachable from here: raw history stays untouched.
    Ok(ClearOutcome {
        cutoff,
        aggregates_cleared,
        history_untouched: true,
    })
}

pub fn delete_history(
    history: &mut dyn HistoryStore,
    _confirmation: DeleteHistoryConfirmation,
) -> Result<(), String> {
    history.delete_all()
}
