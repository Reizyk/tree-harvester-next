//! Runtime state: re-entrancy guard, player-placed log registry, BlockKey cache,
//! active domino-felling jobs, and fast leaf/attachment decay queue.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use mod_api::BlockKey;

use crate::species::TreeSpecies;
use crate::tree::Pos;

const MAX_TRACKED_PLACED_LOGS: usize = 32_768;
const MAX_QUEUED_DECAY: usize = 8_192;
const MAX_CACHED_BLOCK_IDS: usize = 4_096;
const MAX_ACTIVE_FELLING_JOBS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecayKind {
    Leaf(TreeSpecies),
    Attachment,
}

#[derive(Clone, Debug)]
pub struct PendingDecay {
    pub dimension_id: String,
    pub pos: Pos,
    pub drop_origin: Pos,
    pub kind: DecayKind,
}

#[derive(Clone, Debug)]
pub struct PendingFellJob {
    pub player_uuid: u128,
    pub dimension_id: String,
    pub species: TreeSpecies,
    pub drop_origin: Pos,
    pub is_creative: bool,
    pub remaining_logs: VecDeque<Pos>,
    pub all_job_logs: Vec<Pos>,
    pub replant_positions: Vec<Pos>,
    pub leaves: Vec<Pos>,
    pub attachments: Vec<Pos>,
    pub extra_logs_broken: u32,
}

#[derive(Default)]
pub struct RuntimeState {
    pub harvesting_in_progress: bool,
    pub player_placed_logs: HashSet<(String, Pos)>,
    pub felling_jobs: Vec<PendingFellJob>,
    pub active_felling_logs: HashSet<(String, Pos)>,
    pub decay_queue: VecDeque<PendingDecay>,
    pub block_id_cache: HashMap<BlockKey, String>,
}

impl RuntimeState {
    pub fn has_pending_work(&self) -> bool {
        !self.felling_jobs.is_empty() || !self.decay_queue.is_empty()
    }

    pub fn record_player_log(&mut self, dimension_id: &str, pos: Pos) {
        if self.player_placed_logs.len() >= MAX_TRACKED_PLACED_LOGS {
            self.player_placed_logs.clear();
        }
        self.player_placed_logs
            .insert((dimension_id.to_owned(), pos));
    }

    pub fn take_player_log(&mut self, dimension_id: &str, pos: Pos) -> bool {
        self.player_placed_logs
            .remove(&(dimension_id.to_owned(), pos))
    }

    pub fn is_player_log(&self, dimension_id: &str, pos: Pos) -> bool {
        self.player_placed_logs
            .contains(&(dimension_id.to_owned(), pos))
    }

    pub fn is_active_felling_log(&self, dimension_id: &str, pos: Pos) -> bool {
        self.active_felling_logs
            .contains(&(dimension_id.to_owned(), pos))
    }

    /// Registers a gradual domino-felling job. Returns `Err(job)` if the active job cap is reached.
    pub fn enqueue_felling_job(&mut self, job: PendingFellJob) -> Result<(), PendingFellJob> {
        if self.felling_jobs.len() >= MAX_ACTIVE_FELLING_JOBS {
            return Err(job);
        }
        for &pos in &job.all_job_logs {
            self.active_felling_logs
                .insert((job.dimension_id.clone(), pos));
        }
        self.felling_jobs.push(job);
        Ok(())
    }

    pub fn release_felling_logs(&mut self, dimension_id: &str, positions: &[Pos]) {
        for &pos in positions {
            self.active_felling_logs
                .remove(&(dimension_id.to_owned(), pos));
        }
    }

    pub fn cache_block_id(&mut self, key: BlockKey, id: String) {
        if self.block_id_cache.len() >= MAX_CACHED_BLOCK_IDS {
            self.block_id_cache.clear();
        }
        self.block_id_cache.insert(key, id);
    }

    pub fn enqueue_decay(
        &mut self,
        dimension_id: &str,
        drop_origin: Pos,
        kind: DecayKind,
        positions: Vec<Pos>,
    ) {
        for pos in positions {
            if self.decay_queue.len() >= MAX_QUEUED_DECAY {
                break;
            }
            self.decay_queue.push_back(PendingDecay {
                dimension_id: dimension_id.to_owned(),
                pos,
                drop_origin,
                kind,
            });
        }
    }

    pub fn drain_decay(&mut self, max_count: usize) -> Vec<PendingDecay> {
        let count = max_count.min(self.decay_queue.len());
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            if let Some(entry) = self.decay_queue.pop_front() {
                out.push(entry);
            }
        }
        out
    }
}

#[derive(Default)]
pub struct ModState {
    pub inner: Mutex<RuntimeState>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn felling_job_tracks_and_releases_active_logs() {
        let mut state = RuntimeState::default();
        assert!(!state.has_pending_work());

        let logs = vec![Pos::new(0, 65, 0), Pos::new(0, 66, 0), Pos::new(0, 67, 0)];
        let job = PendingFellJob {
            player_uuid: 42,
            dimension_id: "minecraft:overworld".to_owned(),
            species: TreeSpecies::Oak,
            drop_origin: Pos::new(0, 64, 0),
            is_creative: false,
            remaining_logs: logs.iter().copied().collect(),
            all_job_logs: logs.clone(),
            replant_positions: vec![Pos::new(0, 64, 0)],
            leaves: Vec::new(),
            attachments: Vec::new(),
            extra_logs_broken: 0,
        };

        assert!(state.enqueue_felling_job(job).is_ok());
        assert!(state.has_pending_work());
        assert!(state.is_active_felling_log("minecraft:overworld", Pos::new(0, 66, 0)));
        assert!(!state.is_active_felling_log("minecraft:the_nether", Pos::new(0, 66, 0)));

        state.release_felling_logs("minecraft:overworld", &logs);
        assert!(!state.is_active_felling_log("minecraft:overworld", Pos::new(0, 66, 0)));
    }
}
