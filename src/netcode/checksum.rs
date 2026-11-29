//! Deterministic FNV-1a / SplitMix64 checksums for GGRS rollback verification.
//!
//! Never uses `std::collections::hash_map::DefaultHasher` or randomized seeds.

use crate::netcode::rollback::RollbackSnapshot;

const FNV_OFFSET_64: u64 = 0xcbf29ce484222325;
const FNV_PRIME_64: u64 = 0x100000001b3;

#[inline]
fn fnv1a_mix(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(FNV_PRIME_64);
    }
    h
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

/// Compute a stable 64-bit hash over the full rollback snapshot.
pub fn compute_state_hash64(snapshot: &RollbackSnapshot) -> u64 {
    let mut h = fnv1a_mix(FNV_OFFSET_64, &snapshot.sim.state_hash().to_le_bytes());
    h = fnv1a_mix(h, &snapshot.prev_buttons[0].to_le_bytes());
    h = fnv1a_mix(h, &snapshot.prev_buttons[1].to_le_bytes());
    h = fnv1a_mix(h, &[snapshot.round_state.round_number]);
    h = fnv1a_mix(h, &[snapshot.round_state.p1_wins]);
    h = fnv1a_mix(h, &[snapshot.round_state.p2_wins]);
    h = fnv1a_mix(h, &[snapshot.round_state.wins_to_win]);
    match snapshot.round_state.match_winner {
        None => h = fnv1a_mix(h, &[255]),
        Some(w) => h = fnv1a_mix(h, &[w]),
    }
    h = fnv1a_mix(h, &snapshot.round_state.round_over_hold_ticks.to_le_bytes());
    h = fnv1a_mix(h, &snapshot.round_state.round_time_secs.to_le_bytes());
    h = fnv1a_mix(h, &snapshot.round_state.hp_scale_pct.to_le_bytes());
    h
}

/// Compute a 128-bit deterministic checksum compatible with `ggrs::GameStateCell::save`.
pub fn compute_rollback_checksum(snapshot: &RollbackSnapshot) -> u128 {
    let lo = compute_state_hash64(snapshot);
    let hi = splitmix64(lo ^ snapshot.sim.tick.wrapping_mul(0x517cc1b727220a95));
    ((hi as u128) << 64) | (lo as u128)
}
