//! Pre-session LAN compatibility & configuration handshake over UDP.
//!
//! Coordinates protocol version, simulation/snapshot/input versions, `MatchConfig`,
//! asset fingerprint, rollback tuning, and `session_id` before starting `P2PSession`.
//! Note: This handshake is a compatibility & session coordination check, NOT a
//! cryptographic authentication mechanism.

use crate::assist::AssistRegistry;
use crate::character::CharacterRegistry;
use crate::config::MatchConfig;
use crate::netcode::config::RollbackTuningConfig;
use crate::netcode::udp_transport::{LanTransportError, LanUdpSocket, PKT_KIND_HANDSHAKE};
use crate::simulation::{MATCH_STATE_VERSION, SIMULATION_HZ};
use crate::stage::StageRegistry;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

pub const LAN_PROTOCOL_VERSION: u16 = 1;
pub const INPUT_PROTOCOL_VERSION: u16 = 1;
pub const BUILD_COMPAT_ID: &str = "bvn-native-0.1.0-phase5b1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanHandshakeSpec {
    pub protocol_version: u16,
    pub build_compat: String,
    pub sim_version: u32,
    pub snapshot_version: u32,
    pub input_protocol_version: u16,
    pub simulation_hz: u32,
    pub input_delay: usize,
    pub max_prediction_window: usize,
    pub asset_fingerprint: u64,
    pub match_config: MatchConfig,
    pub session_id: u64,
}

impl LanHandshakeSpec {
    pub fn new(
        match_config: MatchConfig,
        tuning: &RollbackTuningConfig,
        asset_fingerprint: u64,
        session_id: u64,
    ) -> Self {
        Self {
            protocol_version: LAN_PROTOCOL_VERSION,
            build_compat: BUILD_COMPAT_ID.to_string(),
            sim_version: MATCH_STATE_VERSION,
            snapshot_version: MATCH_STATE_VERSION,
            input_protocol_version: INPUT_PROTOCOL_VERSION,
            simulation_hz: SIMULATION_HZ,
            input_delay: tuning.input_delay,
            max_prediction_window: tuning.max_prediction_window,
            asset_fingerprint,
            match_config,
            session_id,
        }
    }

    pub fn validate_against_local(
        &self,
        local_fingerprint: u64,
        chars: &CharacterRegistry,
        stages: &StageRegistry,
        assists: &AssistRegistry,
    ) -> Result<(), String> {
        if self.protocol_version != LAN_PROTOCOL_VERSION {
            return Err(format!(
                "protocol version {} != local {}",
                self.protocol_version, LAN_PROTOCOL_VERSION
            ));
        }
        if self.build_compat != BUILD_COMPAT_ID {
            return Err(format!(
                "build compat '{}' != local '{}'",
                self.build_compat, BUILD_COMPAT_ID
            ));
        }
        if self.sim_version != MATCH_STATE_VERSION || self.snapshot_version != MATCH_STATE_VERSION {
            return Err(format!(
                "sim/snapshot version {}/{} != local {}",
                self.sim_version, self.snapshot_version, MATCH_STATE_VERSION
            ));
        }
        if self.input_protocol_version != INPUT_PROTOCOL_VERSION {
            return Err(format!(
                "input protocol {} != local {}",
                self.input_protocol_version, INPUT_PROTOCOL_VERSION
            ));
        }
        if self.simulation_hz != SIMULATION_HZ {
            return Err(format!(
                "simulation_hz {} != local {}",
                self.simulation_hz, SIMULATION_HZ
            ));
        }
        if self.asset_fingerprint == 0 {
            return Err("asset fingerprint cannot be 0 in HostOffer".to_string());
        }
        if local_fingerprint != 0 && self.asset_fingerprint != local_fingerprint {
            return Err(format!(
                "asset fingerprint {:#x} != local {:#x}",
                self.asset_fingerprint, local_fingerprint
            ));
        }
        let validated = self
            .match_config
            .validate_against_catalog(&chars.summaries, stages, assists)
            .map_err(|e| e.to_string())?;
        if self.asset_fingerprint != validated.expected_fingerprint {
            return Err(format!(
                "asset fingerprint {:#x} != catalog expected {:#x}",
                self.asset_fingerprint, validated.expected_fingerprint
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanHandshakeMessage {
    JoinHello {
        protocol_version: u16,
        build_compat: String,
        asset_fingerprint: u64,
    },
    HostOffer {
        spec: LanHandshakeSpec,
    },
    GuestAccept {
        session_id: u64,
    },
    HostStartAck {
        session_id: u64,
    },
    Reject {
        reason: String,
    },
}

#[derive(Clone, Debug)]
pub struct LanAgreedSession {
    pub session_id: u64,
    pub peer_addr: SocketAddr,
    pub spec: LanHandshakeSpec,
}

fn send_hs(
    socket: &mut LanUdpSocket,
    peer: SocketAddr,
    session_id: u64,
    msg: &LanHandshakeMessage,
) -> Result<(), LanTransportError> {
    let bytes =
        serde_json::to_vec(msg).map_err(|e| LanTransportError::SendFailed(e.to_string()))?;
    socket.send_framed(PKT_KIND_HANDSHAKE, session_id, &bytes, peer)?;
    Ok(())
}

/// Host-side handshake: waits for a compatible Guest `JoinHello`, sends `HostOffer`,
/// waits for `GuestAccept`, and replies with `HostStartAck` (idempotent on duplicates).
pub fn run_host_handshake(
    socket: &mut LanUdpSocket,
    spec: LanHandshakeSpec,
    timeout: Duration,
) -> Result<LanAgreedSession, LanTransportError> {
    let start = Instant::now();
    let mut guest_addr: Option<SocketAddr> = None;
    let mut last_send = Instant::now() - Duration::from_secs(1);

    loop {
        if start.elapsed() >= timeout {
            return Err(LanTransportError::Timeout(
                "timed out waiting for LAN guest handshake".to_string(),
            ));
        }
        for (src, _sid, payload) in socket.poll_handshake_packets() {
            let Ok(msg) = serde_json::from_slice::<LanHandshakeMessage>(&payload) else {
                continue;
            };
            match msg {
                LanHandshakeMessage::JoinHello {
                    protocol_version,
                    build_compat,
                    asset_fingerprint,
                } => {
                    if protocol_version != spec.protocol_version {
                        let reason = format!(
                            "protocol version {} != {}",
                            protocol_version, spec.protocol_version
                        );
                        let _ = send_hs(
                            socket,
                            src,
                            spec.session_id,
                            &LanHandshakeMessage::Reject {
                                reason: reason.clone(),
                            },
                        );
                        return Err(LanTransportError::Rejected(reason));
                    }
                    if build_compat != spec.build_compat {
                        let reason =
                            format!("build compat '{build_compat}' != '{}'", spec.build_compat);
                        let _ = send_hs(
                            socket,
                            src,
                            spec.session_id,
                            &LanHandshakeMessage::Reject {
                                reason: reason.clone(),
                            },
                        );
                        return Err(LanTransportError::Rejected(reason));
                    }
                    if asset_fingerprint != 0 && asset_fingerprint != spec.asset_fingerprint {
                        let reason = format!(
                            "asset fingerprint {asset_fingerprint:#x} != {:#x}",
                            spec.asset_fingerprint
                        );
                        let _ = send_hs(
                            socket,
                            src,
                            spec.session_id,
                            &LanHandshakeMessage::Reject {
                                reason: reason.clone(),
                            },
                        );
                        return Err(LanTransportError::Rejected(reason));
                    }
                    if guest_addr.is_none() {
                        guest_addr = Some(src);
                    }
                    if guest_addr == Some(src) {
                        send_hs(
                            socket,
                            src,
                            spec.session_id,
                            &LanHandshakeMessage::HostOffer { spec: spec.clone() },
                        )?;
                        last_send = Instant::now();
                    }
                }
                LanHandshakeMessage::GuestAccept { session_id } => {
                    if session_id == spec.session_id && guest_addr == Some(src) {
                        send_hs(
                            socket,
                            src,
                            spec.session_id,
                            &LanHandshakeMessage::HostStartAck {
                                session_id: spec.session_id,
                            },
                        )?;
                        socket.set_session_filter(spec.session_id, src);
                        return Ok(LanAgreedSession {
                            session_id: spec.session_id,
                            peer_addr: src,
                            spec,
                        });
                    }
                }
                LanHandshakeMessage::Reject { reason } => {
                    return Err(LanTransportError::Rejected(reason));
                }
                _ => {}
            }
        }
        if let Some(addr) = guest_addr {
            if last_send.elapsed() >= Duration::from_millis(80) {
                let _ = send_hs(
                    socket,
                    addr,
                    spec.session_id,
                    &LanHandshakeMessage::HostOffer { spec: spec.clone() },
                );
                last_send = Instant::now();
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Guest-side handshake: sends `JoinHello` to Host, validates `HostOffer` against local
/// registries & fingerprint, sends `GuestAccept`, and awaits `HostStartAck`.
pub fn run_guest_handshake(
    socket: &mut LanUdpSocket,
    host_addr: SocketAddr,
    local_fingerprint: u64,
    chars: &CharacterRegistry,
    stages: &StageRegistry,
    assists: &AssistRegistry,
    timeout: Duration,
) -> Result<LanAgreedSession, LanTransportError> {
    let start = Instant::now();
    let mut last_send = Instant::now() - Duration::from_secs(1);
    let mut agreed_spec: Option<LanHandshakeSpec> = None;

    loop {
        if start.elapsed() >= timeout {
            return Err(LanTransportError::Timeout(format!(
                "timed out connecting to LAN host {host_addr}"
            )));
        }
        if last_send.elapsed() >= Duration::from_millis(80) {
            if let Some(ref spec) = agreed_spec {
                send_hs(
                    socket,
                    host_addr,
                    spec.session_id,
                    &LanHandshakeMessage::GuestAccept {
                        session_id: spec.session_id,
                    },
                )?;
            } else {
                send_hs(
                    socket,
                    host_addr,
                    0,
                    &LanHandshakeMessage::JoinHello {
                        protocol_version: LAN_PROTOCOL_VERSION,
                        build_compat: BUILD_COMPAT_ID.to_string(),
                        asset_fingerprint: local_fingerprint,
                    },
                )?;
            }
            last_send = Instant::now();
        }

        for (src, _sid, payload) in socket.poll_handshake_packets() {
            if src != host_addr {
                continue;
            }
            let Ok(msg) = serde_json::from_slice::<LanHandshakeMessage>(&payload) else {
                continue;
            };
            match msg {
                LanHandshakeMessage::HostOffer { spec } => {
                    if agreed_spec.is_some() {
                        // Idempotent: ignore duplicate HostOffer once validated
                        continue;
                    }
                    if let Err(reason) =
                        spec.validate_against_local(local_fingerprint, chars, stages, assists)
                    {
                        let _ = send_hs(
                            socket,
                            host_addr,
                            spec.session_id,
                            &LanHandshakeMessage::Reject {
                                reason: reason.clone(),
                            },
                        );
                        return Err(LanTransportError::Rejected(reason));
                    }
                    send_hs(
                        socket,
                        host_addr,
                        spec.session_id,
                        &LanHandshakeMessage::GuestAccept {
                            session_id: spec.session_id,
                        },
                    )?;
                    agreed_spec = Some(spec);
                    last_send = Instant::now();
                }
                LanHandshakeMessage::HostStartAck { session_id } => {
                    if let Some(spec) = agreed_spec.take() {
                        if spec.session_id == session_id {
                            socket.set_session_filter(session_id, host_addr);
                            return Ok(LanAgreedSession {
                                session_id,
                                peer_addr: host_addr,
                                spec,
                            });
                        }
                    }
                }
                LanHandshakeMessage::Reject { reason } => {
                    return Err(LanTransportError::Rejected(reason));
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Non-blocking Host handshake state machine for Bevy `Update` polling.
pub struct HostHandshakeMachine {
    spec: LanHandshakeSpec,
    timeout: Duration,
    start: Instant,
    guest_addr: Option<SocketAddr>,
    last_send: Instant,
}

impl HostHandshakeMachine {
    pub fn new(spec: LanHandshakeSpec, timeout: Duration) -> Self {
        let now = Instant::now();
        Self {
            spec,
            timeout,
            start: now,
            guest_addr: None,
            last_send: now - Duration::from_secs(1),
        }
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.start.elapsed().as_secs_f32()
    }

    pub fn poll_step(
        &mut self,
        socket: &mut LanUdpSocket,
    ) -> Result<Option<LanAgreedSession>, LanTransportError> {
        if self.start.elapsed() >= self.timeout {
            return Err(LanTransportError::Timeout(
                "timed out waiting for LAN guest handshake".to_string(),
            ));
        }
        for (src, _sid, payload) in socket.poll_handshake_packets() {
            let Ok(msg) = serde_json::from_slice::<LanHandshakeMessage>(&payload) else {
                continue;
            };
            match msg {
                LanHandshakeMessage::JoinHello {
                    protocol_version,
                    build_compat,
                    asset_fingerprint,
                } => {
                    if protocol_version != self.spec.protocol_version {
                        let reason = format!(
                            "protocol version {} != {}",
                            protocol_version, self.spec.protocol_version
                        );
                        let _ = send_hs(
                            socket,
                            src,
                            self.spec.session_id,
                            &LanHandshakeMessage::Reject {
                                reason: reason.clone(),
                            },
                        );
                        return Err(LanTransportError::Rejected(reason));
                    }
                    if build_compat != self.spec.build_compat {
                        let reason = format!(
                            "build compat '{build_compat}' != '{}'",
                            self.spec.build_compat
                        );
                        let _ = send_hs(
                            socket,
                            src,
                            self.spec.session_id,
                            &LanHandshakeMessage::Reject {
                                reason: reason.clone(),
                            },
                        );
                        return Err(LanTransportError::Rejected(reason));
                    }
                    if asset_fingerprint != 0 && asset_fingerprint != self.spec.asset_fingerprint {
                        let reason = format!(
                            "asset fingerprint {asset_fingerprint:#x} != {:#x}",
                            self.spec.asset_fingerprint
                        );
                        let _ = send_hs(
                            socket,
                            src,
                            self.spec.session_id,
                            &LanHandshakeMessage::Reject {
                                reason: reason.clone(),
                            },
                        );
                        return Err(LanTransportError::Rejected(reason));
                    }
                    if self.guest_addr.is_none() {
                        self.guest_addr = Some(src);
                    }
                    if self.guest_addr == Some(src) {
                        send_hs(
                            socket,
                            src,
                            self.spec.session_id,
                            &LanHandshakeMessage::HostOffer {
                                spec: self.spec.clone(),
                            },
                        )?;
                        self.last_send = Instant::now();
                    }
                }
                LanHandshakeMessage::GuestAccept { session_id } => {
                    if session_id == self.spec.session_id && self.guest_addr == Some(src) {
                        send_hs(
                            socket,
                            src,
                            self.spec.session_id,
                            &LanHandshakeMessage::HostStartAck {
                                session_id: self.spec.session_id,
                            },
                        )?;
                        socket.set_session_filter(self.spec.session_id, src);
                        return Ok(Some(LanAgreedSession {
                            session_id: self.spec.session_id,
                            peer_addr: src,
                            spec: self.spec.clone(),
                        }));
                    }
                }
                LanHandshakeMessage::Reject { reason } => {
                    return Err(LanTransportError::Rejected(reason));
                }
                _ => {}
            }
        }
        if let Some(addr) = self.guest_addr {
            if self.last_send.elapsed() >= Duration::from_millis(80) {
                let _ = send_hs(
                    socket,
                    addr,
                    self.spec.session_id,
                    &LanHandshakeMessage::HostOffer {
                        spec: self.spec.clone(),
                    },
                );
                self.last_send = Instant::now();
            }
        }
        Ok(None)
    }
}

/// Non-blocking Guest handshake state machine for Bevy `Update` polling.
pub struct GuestHandshakeMachine {
    host_addr: SocketAddr,
    local_fingerprint: u64,
    timeout: Duration,
    start: Instant,
    last_send: Instant,
    agreed_spec: Option<LanHandshakeSpec>,
}

impl GuestHandshakeMachine {
    pub fn new(host_addr: SocketAddr, local_fingerprint: u64, timeout: Duration) -> Self {
        let now = Instant::now();
        Self {
            host_addr,
            local_fingerprint,
            timeout,
            start: now,
            last_send: now - Duration::from_secs(1),
            agreed_spec: None,
        }
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.start.elapsed().as_secs_f32()
    }

    pub fn poll_step(
        &mut self,
        socket: &mut LanUdpSocket,
        chars: &CharacterRegistry,
        stages: &StageRegistry,
        assists: &AssistRegistry,
    ) -> Result<Option<LanAgreedSession>, LanTransportError> {
        if self.start.elapsed() >= self.timeout {
            return Err(LanTransportError::Timeout(format!(
                "timed out connecting to LAN host {}",
                self.host_addr
            )));
        }
        if self.last_send.elapsed() >= Duration::from_millis(80) {
            if let Some(ref spec) = self.agreed_spec {
                send_hs(
                    socket,
                    self.host_addr,
                    spec.session_id,
                    &LanHandshakeMessage::GuestAccept {
                        session_id: spec.session_id,
                    },
                )?;
            } else {
                send_hs(
                    socket,
                    self.host_addr,
                    0,
                    &LanHandshakeMessage::JoinHello {
                        protocol_version: LAN_PROTOCOL_VERSION,
                        build_compat: BUILD_COMPAT_ID.to_string(),
                        asset_fingerprint: self.local_fingerprint,
                    },
                )?;
            }
            self.last_send = Instant::now();
        }

        for (src, _sid, payload) in socket.poll_handshake_packets() {
            if src != self.host_addr {
                continue;
            }
            let Ok(msg) = serde_json::from_slice::<LanHandshakeMessage>(&payload) else {
                continue;
            };
            match msg {
                LanHandshakeMessage::HostOffer { spec } => {
                    if self.agreed_spec.is_some() {
                        continue;
                    }
                    if let Err(reason) =
                        spec.validate_against_local(self.local_fingerprint, chars, stages, assists)
                    {
                        let _ = send_hs(
                            socket,
                            self.host_addr,
                            spec.session_id,
                            &LanHandshakeMessage::Reject {
                                reason: reason.clone(),
                            },
                        );
                        return Err(LanTransportError::Rejected(reason));
                    }
                    send_hs(
                        socket,
                        self.host_addr,
                        spec.session_id,
                        &LanHandshakeMessage::GuestAccept {
                            session_id: spec.session_id,
                        },
                    )?;
                    self.agreed_spec = Some(spec);
                    self.last_send = Instant::now();
                }
                LanHandshakeMessage::HostStartAck { session_id } => {
                    if let Some(spec) = self.agreed_spec.take() {
                        if spec.session_id == session_id {
                            socket.set_session_filter(session_id, self.host_addr);
                            return Ok(Some(LanAgreedSession {
                                session_id,
                                peer_addr: self.host_addr,
                                spec,
                            }));
                        }
                    }
                }
                LanHandshakeMessage::Reject { reason } => {
                    return Err(LanTransportError::Rejected(reason));
                }
                _ => {}
            }
        }
        Ok(None)
    }
}
