//! GGRS `Config`, in-memory `Clone` rollback snapshot, and `GgrsRequest` execution host.

use crate::assets::LoadedCharacterAssets;
use crate::assist::LoadedAssistAssets;
use crate::netcode::checksum::compute_rollback_checksum;
use crate::netcode::diagnostics::FrameDiagnosticRecord;
use crate::netcode::input::NetInput;
use crate::simulation::{
    AudioCueEvent, CharacterMoveState, MatchPhase, MatchSimState, DEFAULT_ENERGY_MAX_FP,
    DEFAULT_HP_MAX,
};
use ggrs::{Config, Frame, GgrsRequest, PredictRepeatLast};
use serde::{Deserialize, Serialize};
use std::time::Instant;

pub const ROUND_OVER_HOLD_TICKS: u16 = 90;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NetPeerId(pub u16);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BvnGgrsConfig;

impl Config for BvnGgrsConfig {
    type Input = NetInput;
    type InputPredictor = PredictRepeatLast;
    type State = RollbackSnapshot;
    type Address = NetPeerId;
}

/// Deterministic round/series progression inside rollback state so KO and round
/// transitions remain identical across rollbacks and resimulations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackRoundState {
    pub round_number: u8,
    pub p1_wins: u8,
    pub p2_wins: u8,
    pub wins_to_win: u8,
    pub match_winner: Option<u8>,
    pub round_recorded: bool,
    pub round_over_hold_ticks: u16,
    pub round_time_secs: i32,
    pub hp_scale_pct: u16,
}

impl Default for RollbackRoundState {
    fn default() -> Self {
        Self {
            round_number: 1,
            p1_wins: 0,
            p2_wins: 0,
            wins_to_win: 2,
            match_winner: None,
            round_recorded: false,
            round_over_hold_ticks: 0,
            round_time_secs: 60,
            hp_scale_pct: 100,
        }
    }
}

/// Pure in-memory rollback snapshot containing zero GPU, Bevy, audio, or UI handles.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackSnapshot {
    pub sim: MatchSimState,
    pub prev_buttons: [u16; 2],
    pub round_state: RollbackRoundState,
}

impl RollbackSnapshot {
    pub fn new(sim: MatchSimState, round_state: RollbackRoundState) -> Self {
        Self {
            sim,
            prev_buttons: [0, 0],
            round_state,
        }
    }
}

/// Audio event tagged with simulation frame and whether it happened during resimulation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaggedAudioEvent {
    pub frame: Frame,
    pub is_resimulation: bool,
    pub event: AudioCueEvent,
}

/// Executes `ggrs::GgrsRequest` items in exact GGRS order and tracks rollback metrics.
pub struct RollbackGameHost {
    pub snapshot: RollbackSnapshot,
    pub current_frame: Frame,
    pub confirmed_frame: Frame,
    pub last_saved_frame: Frame,
    pub last_loaded_frame: Frame,
    pub is_resimulating: bool,
    pub rollback_count: u64,
    pub last_rollback_distance: u32,
    pub max_rollback_distance: u32,
    pub last_checksum: u128,
    pub last_step_us: u64,
    pub last_resim_us: u64,
    pub peak_resim_us: u64,
    pub tagged_audio_events: Vec<TaggedAudioEvent>,
    /// Optional deterministic state-corruption hook for desync detection tests.
    pub inject_desync_at_frame: Option<Frame>,
    /// Optional target frame to snapshot the confirmed state hash at.
    pub target_frame: Option<Frame>,
    pub target_frame_hash: Option<u64>,
    /// Optional frame-by-frame diagnostic log.
    pub enable_diagnostics: bool,
    pub diag_role_label: String,
    pub diag_records: Vec<FrameDiagnosticRecord>,
}

impl RollbackGameHost {
    pub fn new(snapshot: RollbackSnapshot) -> Self {
        let initial_checksum = compute_rollback_checksum(&snapshot);
        Self {
            snapshot,
            current_frame: 0,
            confirmed_frame: -1,
            last_saved_frame: -1,
            last_loaded_frame: -1,
            is_resimulating: false,
            rollback_count: 0,
            last_rollback_distance: 0,
            max_rollback_distance: 0,
            last_checksum: initial_checksum,
            last_step_us: 0,
            last_resim_us: 0,
            peak_resim_us: 0,
            tagged_audio_events: Vec::new(),
            inject_desync_at_frame: None,
            target_frame: None,
            target_frame_hash: None,
            enable_diagnostics: false,
            diag_role_label: "Local".to_string(),
            diag_records: Vec::new(),
        }
    }

    /// Process a batch of GGRS requests in exact order (`SaveGameState`, `LoadGameState`, `AdvanceFrame`).
    pub fn process_requests<C>(
        &mut self,
        requests: Vec<GgrsRequest<C>>,
        variants: &[LoadedCharacterAssets],
        assists: &[LoadedAssistAssets],
    ) where
        C: Config<Input = NetInput, State = RollbackSnapshot>,
    {
        self.tagged_audio_events.clear();
        let mut resim_start: Option<Instant> = None;

        for req in requests {
            match req {
                GgrsRequest::SaveGameState { cell, frame } => {
                    let hash_before = self.snapshot.sim.state_hash();
                    let checksum = compute_rollback_checksum(&self.snapshot);
                    self.last_saved_frame = frame;
                    self.last_checksum = checksum;
                    cell.save(frame, Some(self.snapshot.clone()), Some(checksum));
                    if self.enable_diagnostics {
                        self.diag_records.push(FrameDiagnosticRecord {
                            role: self.diag_role_label.clone(),
                            session_current_frame: self.current_frame,
                            confirmed_frame: self.confirmed_frame,
                            host_frame: self.current_frame,
                            sim_tick: self.snapshot.sim.tick,
                            request_type: "SaveGameState".to_string(),
                            request_frame: Some(frame),
                            local_submit_idx: None,
                            p1_input_bits: None,
                            p2_input_bits: None,
                            p1_status: None,
                            p2_status: None,
                            prev_buttons: self.snapshot.prev_buttons,
                            rollback_from: None,
                            rollback_to: None,
                            hash_before: format!("{hash_before:#018x}"),
                            hash_after: format!("{hash_before:#018x}"),
                            checksum_after: format!("{checksum:#034x}"),
                            round_number: self.snapshot.round_state.round_number,
                            next_entity_id: self.snapshot.sim.next_entity_id,
                        });
                    }
                }
                GgrsRequest::LoadGameState { cell, frame } => {
                    if let Some(loaded) = cell.load() {
                        let hash_before = self.snapshot.sim.state_hash();
                        let prev_frame = self.current_frame;
                        let dist = (self.current_frame - frame).max(0) as u32;
                        self.snapshot = loaded;
                        self.last_loaded_frame = frame;
                        self.current_frame = frame;
                        if self.target_frame.is_some_and(|tf| frame <= tf) {
                            self.target_frame_hash = None;
                        }
                        self.is_resimulating = true;
                        self.rollback_count += 1;
                        self.last_rollback_distance = dist;
                        if dist > self.max_rollback_distance {
                            self.max_rollback_distance = dist;
                        }
                        if resim_start.is_none() {
                            resim_start = Some(Instant::now());
                        }
                        if self.enable_diagnostics {
                            let hash_after = self.snapshot.sim.state_hash();
                            let checksum = compute_rollback_checksum(&self.snapshot);
                            self.diag_records.push(FrameDiagnosticRecord {
                                role: self.diag_role_label.clone(),
                                session_current_frame: self.current_frame,
                                confirmed_frame: self.confirmed_frame,
                                host_frame: self.current_frame,
                                sim_tick: self.snapshot.sim.tick,
                                request_type: "LoadGameState".to_string(),
                                request_frame: Some(frame),
                                local_submit_idx: None,
                                p1_input_bits: None,
                                p2_input_bits: None,
                                p1_status: None,
                                p2_status: None,
                                prev_buttons: self.snapshot.prev_buttons,
                                rollback_from: Some(prev_frame),
                                rollback_to: Some(frame),
                                hash_before: format!("{hash_before:#018x}"),
                                hash_after: format!("{hash_after:#018x}"),
                                checksum_after: format!("{checksum:#034x}"),
                                round_number: self.snapshot.round_state.round_number,
                                next_entity_id: self.snapshot.sim.next_entity_id,
                            });
                        }
                    }
                }
                GgrsRequest::AdvanceFrame { inputs } => {
                    let step_start = Instant::now();
                    let hash_before = self.snapshot.sim.state_hash();
                    let prev_btns_before = self.snapshot.prev_buttons;
                    let p0 = NetInput::from_ggrs_input(inputs[0].0, inputs[0].1);
                    let p1 = NetInput::from_ggrs_input(inputs[1].0, inputs[1].1);

                    let prev0 = NetInput::from_bits(self.snapshot.prev_buttons[0]);
                    let prev1 = NetInput::from_bits(self.snapshot.prev_buttons[1]);

                    let fighter_inputs = [p0.to_fighter_input(prev0), p1.to_fighter_input(prev1)];
                    self.snapshot.prev_buttons = [p0.buttons, p1.buttons];

                    self.snapshot
                        .sim
                        .step_with_assists(fighter_inputs, variants, assists);

                    if self.inject_desync_at_frame == Some(self.current_frame) {
                        self.snapshot.sim.fighters[0].hp =
                            self.snapshot.sim.fighters[0].hp.saturating_sub(1);
                    }

                    advance_deterministic_round_state(&mut self.snapshot);

                    let frame = self.current_frame;
                    let is_resim = self.is_resimulating;
                    for ev in self.snapshot.sim.tick_audio_events.iter().cloned() {
                        self.tagged_audio_events.push(TaggedAudioEvent {
                            frame,
                            is_resimulation: is_resim,
                            event: ev,
                        });
                    }

                    self.current_frame += 1;
                    self.last_checksum = compute_rollback_checksum(&self.snapshot);
                    if self.target_frame == Some(frame) {
                        self.target_frame_hash = Some(self.snapshot.sim.state_hash());
                    }
                    if self.enable_diagnostics {
                        let hash_after = self.snapshot.sim.state_hash();
                        self.diag_records.push(FrameDiagnosticRecord {
                            role: self.diag_role_label.clone(),
                            session_current_frame: frame,
                            confirmed_frame: self.confirmed_frame,
                            host_frame: frame,
                            sim_tick: self.snapshot.sim.tick,
                            request_type: "AdvanceFrame".to_string(),
                            request_frame: Some(frame),
                            local_submit_idx: None,
                            p1_input_bits: Some(p0.buttons),
                            p2_input_bits: Some(p1.buttons),
                            p1_status: Some(format!("{:?}", inputs[0].1)),
                            p2_status: Some(format!("{:?}", inputs[1].1)),
                            prev_buttons: prev_btns_before,
                            rollback_from: None,
                            rollback_to: None,
                            hash_before: format!("{hash_before:#018x}"),
                            hash_after: format!("{hash_after:#018x}"),
                            checksum_after: format!("{:#034x}", self.last_checksum),
                            round_number: self.snapshot.round_state.round_number,
                            next_entity_id: self.snapshot.sim.next_entity_id,
                        });
                    }
                    self.last_step_us = step_start.elapsed().as_micros() as u64;
                }
            }
        }

        if let Some(start) = resim_start {
            let elapsed_us = start.elapsed().as_micros() as u64;
            self.last_resim_us = elapsed_us;
            if elapsed_us > self.peak_resim_us {
                self.peak_resim_us = elapsed_us;
            }
        }
        self.is_resimulating = false;
    }
}

pub fn advance_deterministic_round_state(snapshot: &mut RollbackSnapshot) {
    let rs = &mut snapshot.round_state;
    if rs.wins_to_win == 0 || rs.match_winner.is_some() {
        return;
    }
    if let MatchPhase::RoundOver { winner } = snapshot.sim.phase {
        if !rs.round_recorded {
            rs.round_recorded = true;
            match winner {
                Some(0) => rs.p1_wins = rs.p1_wins.saturating_add(1),
                Some(1) => rs.p2_wins = rs.p2_wins.saturating_add(1),
                _ => {}
            }
            if rs.p1_wins >= rs.wins_to_win {
                rs.match_winner = Some(0);
            } else if rs.p2_wins >= rs.wins_to_win {
                rs.match_winner = Some(1);
            }
        }
        if rs.match_winner.is_none() {
            rs.round_over_hold_ticks = rs.round_over_hold_ticks.saturating_add(1);
            if rs.round_over_hold_ticks >= ROUND_OVER_HOLD_TICKS {
                rs.round_number = rs.round_number.saturating_add(1);
                rs.round_recorded = false;
                rs.round_over_hold_ticks = 0;
                reset_sim_for_next_round(&mut snapshot.sim, rs.round_time_secs, rs.hp_scale_pct);
            }
        }
    }
}

fn reset_sim_for_next_round(sim: &mut MatchSimState, round_time_secs: i32, hp_scale_pct: u16) {
    sim.phase = MatchPhase::Fighting;
    sim.round_timer_secs = round_time_secs.max(10);
    sim.timer_anim_counter = 0;
    sim.freeze_owner = None;
    sim.freeze_face_id = None;
    sim.projectiles.clear();
    sim.assists.clear();

    let scaled_hp = ((DEFAULT_HP_MAX as i64 * hp_scale_pct as i64) / 100).max(100) as i32;
    let spawns = [
        (sim.stage.p1_spawn_x_fp, sim.stage.p1_spawn_y_fp, true),
        (sim.stage.p2_spawn_x_fp, sim.stage.p2_spawn_y_fp, false),
    ];
    for (idx, fighter) in sim.fighters.iter_mut().enumerate() {
        let (sx, sy, facing) = spawns[idx];
        fighter.state = CharacterMoveState::Idle;
        fighter.hp = scaled_hp;
        fighter.hp_max = scaled_hp;
        fighter.energy_fp = DEFAULT_ENERGY_MAX_FP;
        fighter.energy_overload = false;
        fighter.energy_add_gap = 0;
        // `fzqi` persists across rounds: `GameState.resetFight` only resets HP/position/direct.
        fighter.buff_attack_bonus_pct = 0;
        fighter.buff_attack_ticks_left = 0;
        fighter.buff_defense_bonus_pct = 0;
        fighter.buff_defense_ticks_left = 0;
        fighter.hp_frac_fp = 0;
        fighter.x_fp = sx;
        fighter.y_fp = sy;
        fighter.vx_fp = 0;
        fighter.vy_fp = 0;
        fighter.damping_x_fp = 0;
        fighter.damping_y_fp = 0;
        fighter.g_fp = 0;
        fighter.is_apply_g = true;
        fighter.is_in_air = false;
        fighter.is_touch_floor = false;
        fighter.is_touch_bottom = true;
        fighter.facing_right = facing;
        fighter.hurt_hold_frames = 0;
        fighter.defense_hold_frames = 0;
        fighter.hurt_fly_state = 0;
        fighter.hurt_fly_frame = 0;
        fighter.hurt_down_frame = 0;
        fighter.active_skill_id = None;
        fighter.last_hurt_hit_id = None;
        fighter.last_defense_hit_id = None;
        fighter.hit_target_checker = None;
        fighter.hit_target_action = None;
        fighter.touch_floor_action = None;
        fighter.touch_floor_break_act = false;
        fighter.hit_vo_overrides.clear();
        fighter.move_target = None;
        fighter.nested_children.clear();
        fighter.anim.playing = true;
    }
}
