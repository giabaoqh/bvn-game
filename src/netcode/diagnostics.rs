//! Rollback diagnostics, overlay telemetry, and desync report generation.

use crate::netcode::rollback::RollbackGameHost;
use bevy::prelude::Resource;
use ggrs::Frame;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FighterDesyncSummary {
    pub id: u8,
    pub state: String,
    pub hp: i32,
    pub x_fp: i32,
    pub y_fp: i32,
    pub vx_fp: i32,
    pub vy_fp: i32,
    pub facing_right: bool,
    pub anim_clip: usize,
    pub anim_frame: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesyncDiagnosticReport {
    pub frame: Frame,
    pub local_checksum_hex: String,
    pub remote_checksum_hex: String,
    pub asset_fingerprint_hex: String,
    pub sim_tick: u64,
    pub next_entity_id: u32,
    pub projectile_count: usize,
    pub assist_count: usize,
    pub p1: FighterDesyncSummary,
    pub p2: FighterDesyncSummary,
}

impl DesyncDiagnosticReport {
    pub fn from_host(
        host: &RollbackGameHost,
        frame: Frame,
        local_checksum: u128,
        remote_checksum: u128,
    ) -> Self {
        let sim = &host.snapshot.sim;
        let summarize = |idx: usize| {
            let f = &sim.fighters[idx];
            FighterDesyncSummary {
                id: f.id,
                state: format!("{:?}", f.state),
                hp: f.hp,
                x_fp: f.x_fp,
                y_fp: f.y_fp,
                vx_fp: f.vx_fp,
                vy_fp: f.vy_fp,
                facing_right: f.facing_right,
                anim_clip: f.anim.clip_index,
                anim_frame: f.anim.frame_cursor,
            }
        };
        Self {
            frame,
            local_checksum_hex: format!("{local_checksum:#034x}"),
            remote_checksum_hex: format!("{remote_checksum:#034x}"),
            asset_fingerprint_hex: format!("{:#018x}", sim.asset_fingerprint),
            sim_tick: sim.tick,
            next_entity_id: sim.next_entity_id,
            projectile_count: sim.projectiles.len(),
            assist_count: sim.assists.len(),
            p1: summarize(0),
            p2: summarize(1),
        }
    }

    pub fn format_summary(&self) -> String {
        format!(
            "DESYNC @ frame={} sim_tick={} local={} remote={} fp={} entities=(next={},proj={},assist={}) P1=({},hp={},x={},y={}) P2=({},hp={},x={},y={})",
            self.frame,
            self.sim_tick,
            self.local_checksum_hex,
            self.remote_checksum_hex,
            self.asset_fingerprint_hex,
            self.next_entity_id,
            self.projectile_count,
            self.assist_count,
            self.p1.state,
            self.p1.hp,
            self.p1.x_fp,
            self.p1.y_fp,
            self.p2.state,
            self.p2.hp,
            self.p2.x_fp,
            self.p2.y_fp,
        )
    }
}

/// Live telemetry shown in the debug overlay when rollback diagnostics are enabled.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct RollbackOverlayStats {
    pub active: bool,
    pub mode_label: String,
    pub current_frame: Frame,
    pub confirmed_frame: Frame,
    pub predicted_frames: i32,
    pub rollback_count: u64,
    pub last_rollback_distance: u32,
    pub max_rollback_distance: u32,
    pub input_delay: usize,
    pub snapshot_count: usize,
    pub snapshot_bytes_est: usize,
    pub state_checksum_hex: String,
    pub desync_count: u64,
    pub last_step_us: u64,
    pub last_resim_us: u64,
    pub ping_display: String,
    pub local_handle: Option<usize>,
    pub session_state: String,
    pub max_prediction_window: usize,
    pub local_frames_behind: Option<i32>,
    pub remote_frames_behind: Option<i32>,
    pub send_queue_len: Option<usize>,
}

impl Default for RollbackOverlayStats {
    fn default() -> Self {
        Self {
            active: false,
            mode_label: "Local".to_string(),
            current_frame: 0,
            confirmed_frame: -1,
            predicted_frames: 0,
            rollback_count: 0,
            last_rollback_distance: 0,
            max_rollback_distance: 0,
            input_delay: 2,
            snapshot_count: 0,
            snapshot_bytes_est: std::mem::size_of::<crate::netcode::rollback::RollbackSnapshot>(),
            state_checksum_hex: "0x0".to_string(),
            desync_count: 0,
            last_step_us: 0,
            last_resim_us: 0,
            ping_display: "N/A".to_string(),
            local_handle: None,
            session_state: "Local".to_string(),
            max_prediction_window: 8,
            local_frames_behind: None,
            remote_frames_behind: None,
            send_queue_len: None,
        }
    }
}

impl RollbackOverlayStats {
    pub fn update_from_host(
        &mut self,
        host: &RollbackGameHost,
        input_delay: usize,
        max_window: usize,
    ) {
        self.active = true;
        self.current_frame = host.current_frame;
        self.confirmed_frame = host.confirmed_frame;
        self.predicted_frames = (host.current_frame - host.confirmed_frame).max(0);
        self.rollback_count = host.rollback_count;
        self.last_rollback_distance = host.last_rollback_distance;
        self.max_rollback_distance = host.max_rollback_distance;
        self.input_delay = input_delay;
        self.snapshot_count = max_window + 1;
        self.snapshot_bytes_est = std::mem::size_of::<crate::netcode::rollback::RollbackSnapshot>()
            + host.snapshot.sim.projectiles.len()
                * std::mem::size_of::<crate::simulation::SkillEntityState>()
            + host.snapshot.sim.assists.len()
                * std::mem::size_of::<crate::simulation::AssistEntityState>();
        self.state_checksum_hex = format!("{:#018x}", host.last_checksum as u64);
        self.last_step_us = host.last_step_us;
        self.last_resim_us = host.last_resim_us;
        self.ping_display = "N/A".to_string();
    }
}

/// Per-event / per-frame diagnostic record written to JSONL when `--diag-log` is enabled.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FrameDiagnosticRecord {
    pub role: String,
    pub session_current_frame: i32,
    pub confirmed_frame: i32,
    pub host_frame: i32,
    pub sim_tick: u64,
    pub request_type: String,
    pub request_frame: Option<i32>,
    pub local_submit_idx: Option<usize>,
    pub p1_input_bits: Option<u16>,
    pub p2_input_bits: Option<u16>,
    pub p1_status: Option<String>,
    pub p2_status: Option<String>,
    pub prev_buttons: [u16; 2],
    pub rollback_from: Option<i32>,
    pub rollback_to: Option<i32>,
    pub hash_before: String,
    pub hash_after: String,
    pub checksum_after: String,
    pub round_number: u8,
    pub next_entity_id: u32,
}
