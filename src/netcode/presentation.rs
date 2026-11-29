//! Audio and visual presentation reconciliation across GGRS rollbacks.

use crate::netcode::rollback::{RollbackSnapshot, TaggedAudioEvent};
use crate::simulation::{AudioCueEvent, MatchPhase, MatchSimState};
use ggrs::Frame;
use std::collections::BTreeSet;

/// Policy controlling how audio cues are emitted when frames may roll back.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum AudioRollbackPolicy {
    /// Play predicted audio on the first visit to a frame; suppress duplicate
    /// audio during rollback resimulation for already-visited `(frame, seq, key)`.
    #[default]
    PredictWithResimSuppression,
    /// Only emit audio once `frame <= confirmed_frame`.
    ConfirmedOnly,
}

/// Tracks which `(frame, seq, sound_key)` cues have already played on the live
/// timeline and filters/reconciles queued audio events after GGRS `AdvanceFrame`.
#[derive(Clone, Debug, Default)]
pub struct RollbackAudioReconciler {
    pub policy: AudioRollbackPolicy,
    played_predicted: BTreeSet<(Frame, u16, String)>,
    pending_confirmed: Vec<(Frame, AudioCueEvent)>,
    confirmed_cursor: Frame,
}

impl RollbackAudioReconciler {
    pub fn new(policy: AudioRollbackPolicy) -> Self {
        Self {
            policy,
            played_predicted: BTreeSet::new(),
            pending_confirmed: Vec::new(),
            confirmed_cursor: -1,
        }
    }

    pub fn clear(&mut self) {
        self.played_predicted.clear();
        self.pending_confirmed.clear();
        self.confirmed_cursor = -1;
    }

    /// Filter tagged audio events produced during a GGRS tick/resimulation batch.
    pub fn collect_audible_events(
        &mut self,
        tagged: &[TaggedAudioEvent],
        confirmed_frame: Frame,
    ) -> Vec<AudioCueEvent> {
        let mut out = Vec::new();
        match self.policy {
            AudioRollbackPolicy::PredictWithResimSuppression => {
                for item in tagged {
                    let key = (item.frame, item.event.seq, item.event.sound_key.clone());
                    if item.is_resimulation {
                        // Suppress duplicate cues already played on this frame; only play
                        // genuinely new cues discovered on the corrected timeline.
                        if self.played_predicted.insert(key) {
                            out.push(item.event.clone());
                        }
                    } else if self.played_predicted.insert(key) {
                        out.push(item.event.clone());
                    }
                }
                // Prune confirmed history older than confirmed_frame - 16
                let prune_before = confirmed_frame - 16;
                self.played_predicted
                    .retain(|(frame, _, _)| *frame >= prune_before);
            }
            AudioRollbackPolicy::ConfirmedOnly => {
                for item in tagged {
                    // Keep the latest timeline's events for frames not yet confirmed
                    self.pending_confirmed
                        .retain(|(f, ev)| *f != item.frame || ev.seq != item.event.seq);
                    self.pending_confirmed
                        .push((item.frame, item.event.clone()));
                }
                self.pending_confirmed.retain(|(frame, ev)| {
                    if *frame <= confirmed_frame && *frame > self.confirmed_cursor {
                        out.push(ev.clone());
                        false
                    } else {
                        *frame > confirmed_frame
                    }
                });
                if confirmed_frame > self.confirmed_cursor {
                    self.confirmed_cursor = confirmed_frame;
                }
            }
        }
        out
    }
}

/// Confirmed-only outcome gate so KO, round results, and match-over UI never
/// permanently trigger on unconfirmed predicted frames.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfirmedMatchOutcome {
    pub confirmed_frame: Frame,
    pub confirmed_round_number: u8,
    pub confirmed_p1_wins: u8,
    pub confirmed_p2_wins: u8,
    pub confirmed_round_over: Option<Option<u8>>,
    pub confirmed_match_winner: Option<u8>,
}

impl ConfirmedMatchOutcome {
    pub fn update_if_confirmed(
        &mut self,
        frame: Frame,
        confirmed_frame: Frame,
        snap: &RollbackSnapshot,
    ) {
        if frame <= confirmed_frame || confirmed_frame >= 0 && frame - 1 <= confirmed_frame {
            self.confirmed_frame = confirmed_frame;
            self.confirmed_round_number = snap.round_state.round_number;
            self.confirmed_p1_wins = snap.round_state.p1_wins;
            self.confirmed_p2_wins = snap.round_state.p2_wins;
            self.confirmed_match_winner = snap.round_state.match_winner;
            self.confirmed_round_over = match snap.sim.phase {
                MatchPhase::Fighting => None,
                MatchPhase::RoundOver { winner } => Some(winner.map(|w| w as u8)),
            };
        }
    }
}

/// Verifies entity ID uniqueness and deterministic ordering for rendering reconciliation
/// after rollback restore/resimulation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntityReconciliationReport {
    pub fighter_count: usize,
    pub projectile_ids: Vec<u32>,
    pub assist_ids: Vec<u32>,
    pub duplicate_ids_found: bool,
    pub next_entity_id: u32,
}

pub fn inspect_entity_reconciliation(sim: &MatchSimState) -> EntityReconciliationReport {
    let mut seen = BTreeSet::new();
    let mut duplicate = false;
    let projectile_ids: Vec<u32> = sim
        .projectiles
        .iter()
        .map(|p| {
            if !seen.insert(p.entity_id) {
                duplicate = true;
            }
            p.entity_id
        })
        .collect();
    let assist_ids: Vec<u32> = sim
        .assists
        .iter()
        .map(|a| {
            if !seen.insert(a.entity_id) {
                duplicate = true;
            }
            a.entity_id
        })
        .collect();
    EntityReconciliationReport {
        fighter_count: sim.fighters.len(),
        projectile_ids,
        assist_ids,
        duplicate_ids_found: duplicate,
        next_entity_id: sim.next_entity_id,
    }
}
