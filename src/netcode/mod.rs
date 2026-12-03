//! Deterministic rollback netcode module powered by GGRS 0.13.0.
//!
//! Phase 5A integrates GGRS `SyncTestSession`, simulated P2P transport, rollback-safe
//! bitmask inputs, FNV-1a checksums, presentation reconciliation, and diagnostics
//! without enabling live online matchmaking or remote sockets.

pub mod checksum;
pub mod config;
pub mod connection_fallback;
pub mod diagnostics;
pub mod discovery;
pub mod handshake;
pub mod ice_session;
pub mod input;
pub mod internet_cli;
pub mod internet_peer;
pub mod internet_transport;
pub mod lan_gui;
pub mod lan_session;
pub mod lobby;
pub mod manual_signaling;
pub mod net_diag;
pub mod presentation;
pub mod replay_fixture;
pub mod rollback;
pub mod session;
pub mod stun_client;
pub mod test_transport;
pub mod transport_abstraction;
pub mod udp_transport;

use bevy::prelude::*;
use diagnostics::RollbackOverlayStats;

pub struct BvnNetcodePlugin;

impl Plugin for BvnNetcodePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RollbackOverlayStats>();
    }
}
