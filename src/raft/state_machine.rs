use crate::error::Result;
use crate::raft::proposal::Proposal;
use crate::storage::{BatchOp, Storage};
use std::sync::Arc;
use tracing::debug;

/// State machine that applies committed Raft entries to storage
pub struct StateMachine {
    storage: Arc<dyn Storage>,
}

impl StateMachine {
    pub fn new(storage: Arc<dyn Storage>) -> Self {
        Self { storage }
    }

    /// Apply committed proposals in one storage write, in log order.
    pub async fn apply_batch(&self, proposals: Vec<Proposal>) -> Result<()> {
        let ops = proposals
            .into_iter()
            .map(|p| match p {
                Proposal::Put { key, value } => BatchOp::Put(key, value),
                Proposal::Delete { key } => BatchOp::Delete(key),
            })
            .collect::<Vec<_>>();
        debug!("Applying {} committed proposals", ops.len());
        self.storage.write_batch(ops).await
    }
}
