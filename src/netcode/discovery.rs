//! Non-blocking LAN Room Discovery over UDP broadcast (`255.255.255.255:<port>`).
//!
//! Only used when Host explicitly advertises an open lobby room and Guest scans
//! in `AppState::DiscoverRooms`. Never runs during active `InMatch` simulation and
//! never auto-connects.

use crate::netcode::handshake::{BUILD_COMPAT_ID, INPUT_PROTOCOL_VERSION};
use crate::netcode::lobby::LOBBY_PROTOCOL_VERSION;
use crate::simulation::MATCH_STATE_VERSION;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

pub const DISCOVERY_MAGIC: [u8; 4] = *b"BVND";
pub const DISCOVERY_PROTOCOL_VERSION: u16 = 1;
pub const MAX_DISCOVERY_PACKET_BYTES: usize = 1024;
pub const DISCOVERY_BEACON_MIN_INTERVAL: Duration = Duration::from_millis(500);
pub const DISCOVERY_ROOM_TTL: Duration = Duration::from_secs(4);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanDiscoveryPacket {
    pub magic: [u8; 4],
    pub discovery_protocol_version: u16,
    pub lobby_protocol_version: u16,
    pub build_compat: String,
    pub sim_version: u32,
    pub input_protocol_version: u16,
    pub room_id: u64,
    pub room_name: String,
    pub host_game_port: u16,
    pub advertised_ip: Option<Ipv4Addr>,
    pub player_count: u8,
    pub max_players: u8,
    pub available: bool,
    pub input_delay: usize,
    pub max_prediction_window: usize,
}

impl LanDiscoveryPacket {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        room_id: u64,
        room_name: String,
        host_game_port: u16,
        advertised_ip: Option<Ipv4Addr>,
        player_count: u8,
        available: bool,
        input_delay: usize,
        max_prediction_window: usize,
    ) -> Self {
        Self {
            magic: DISCOVERY_MAGIC,
            discovery_protocol_version: DISCOVERY_PROTOCOL_VERSION,
            lobby_protocol_version: LOBBY_PROTOCOL_VERSION,
            build_compat: BUILD_COMPAT_ID.to_string(),
            sim_version: MATCH_STATE_VERSION,
            input_protocol_version: INPUT_PROTOCOL_VERSION,
            room_id,
            room_name,
            host_game_port,
            advertised_ip,
            player_count,
            max_players: 2,
            available,
            input_delay,
            max_prediction_window,
        }
    }

    pub fn validate_compat(&self) -> Result<(), String> {
        if self.magic != DISCOVERY_MAGIC {
            return Err("Invalid discovery magic".to_string());
        }
        if self.discovery_protocol_version != DISCOVERY_PROTOCOL_VERSION {
            return Err(format!(
                "Discovery protocol {} != local {}",
                self.discovery_protocol_version, DISCOVERY_PROTOCOL_VERSION
            ));
        }
        if self.lobby_protocol_version != LOBBY_PROTOCOL_VERSION {
            return Err(format!(
                "Lobby protocol {} != local {}",
                self.lobby_protocol_version, LOBBY_PROTOCOL_VERSION
            ));
        }
        if self.build_compat != BUILD_COMPAT_ID {
            return Err(format!(
                "Build compat '{}' != '{}'",
                self.build_compat, BUILD_COMPAT_ID
            ));
        }
        if self.sim_version != MATCH_STATE_VERSION {
            return Err(format!(
                "Simulation version {} != {}",
                self.sim_version, MATCH_STATE_VERSION
            ));
        }
        if self.input_protocol_version != INPUT_PROTOCOL_VERSION {
            return Err(format!(
                "Input protocol {} != {}",
                self.input_protocol_version, INPUT_PROTOCOL_VERSION
            ));
        }
        if self.room_name.trim().is_empty() || self.room_name.len() > 32 {
            return Err("Invalid room name".to_string());
        }
        if self.host_game_port < 1024 {
            return Err("Invalid host game port".to_string());
        }
        if self.max_players != 2 {
            return Err("Invalid max_players".to_string());
        }
        Ok(())
    }
}

/// Non-blocking Host UDP broadcast beacon with strict 500ms rate limit.
pub struct LanDiscoveryBeacon {
    socket: UdpSocket,
    discovery_port: u16,
    last_sent: Option<Instant>,
    pub packets_sent: u64,
}

impl LanDiscoveryBeacon {
    pub fn bind(discovery_port: u16) -> Result<Self, String> {
        let socket = UdpSocket::bind("0.0.0.0:0")
            .map_err(|e| format!("Failed to bind discovery beacon socket: {e}"))?;
        socket
            .set_nonblocking(true)
            .map_err(|e| format!("Failed to set nonblocking beacon: {e}"))?;
        socket
            .set_broadcast(true)
            .map_err(|e| format!("Failed to enable SO_BROADCAST: {e}"))?;
        Ok(Self {
            socket,
            discovery_port,
            last_sent: None,
            packets_sent: 0,
        })
    }

    pub fn discovery_port(&self) -> u16 {
        self.discovery_port
    }

    /// Broadcast packet if `DISCOVERY_BEACON_MIN_INTERVAL` has elapsed since last send.
    pub fn maybe_send(&mut self, pkt: &LanDiscoveryPacket) -> Result<bool, String> {
        let now = Instant::now();
        if let Some(prev) = self.last_sent {
            if now.saturating_duration_since(prev) < DISCOVERY_BEACON_MIN_INTERVAL {
                return Ok(false);
            }
        }
        let encoded = bincode::serialize(pkt).map_err(|e| format!("beacon serialize: {e}"))?;
        if encoded.len() > MAX_DISCOVERY_PACKET_BYTES {
            return Err(format!(
                "Discovery packet {} bytes exceeds limit {}",
                encoded.len(),
                MAX_DISCOVERY_PACKET_BYTES
            ));
        }

        // Send to LAN broadcast AND localhost so both multi-PC LAN and same-PC dual-window work seamlessly.
        let bcast = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::BROADCAST, self.discovery_port));
        let lo = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.discovery_port));
        let _ = self.socket.send_to(&encoded, bcast);
        let _ = self.socket.send_to(&encoded, lo);
        self.last_sent = Some(now);
        self.packets_sent += 1;
        Ok(true)
    }
}

#[derive(Clone, Debug)]
pub struct DiscoveredRoomEntry {
    pub room_id: u64,
    pub room_name: String,
    pub connect_ip: Ipv4Addr,
    pub game_port: u16,
    pub player_count: u8,
    pub max_players: u8,
    pub available: bool,
    pub input_delay: usize,
    pub max_prediction_window: usize,
    pub last_seen: Instant,
}

/// Non-blocking Guest LAN discovery listener with deduplication, size caps, and TTL expiry.
pub struct LanDiscoveryListener {
    socket: UdpSocket,
    recv_buf: Vec<u8>,
    pub rooms: BTreeMap<u64, DiscoveredRoomEntry>,
    pub malformed_dropped: u64,
    pub incompatible_dropped: u64,
    pub oversized_dropped: u64,
}

impl LanDiscoveryListener {
    pub fn bind(discovery_port: u16) -> Result<Self, String> {
        let bind_addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, discovery_port));
        let socket = UdpSocket::bind(bind_addr).map_err(|e| {
            format!(
                "Cannot listen for LAN discovery on UDP {bind_addr} ({e}). Use Join LAN Room with manual IP instead."
            )
        })?;
        socket
            .set_nonblocking(true)
            .map_err(|e| format!("set_nonblocking failed: {e}"))?;
        Ok(Self {
            socket,
            recv_buf: vec![0u8; MAX_DISCOVERY_PACKET_BYTES + 256],
            rooms: BTreeMap::new(),
            malformed_dropped: 0,
            incompatible_dropped: 0,
            oversized_dropped: 0,
        })
    }

    pub fn local_addr(&self) -> Result<SocketAddr, std::io::Error> {
        self.socket.local_addr()
    }

    /// Drain pending discovery UDP datagrams non-blockingly and prune expired rooms.
    pub fn poll_and_prune(&mut self, ttl: Duration) {
        let now = Instant::now();
        for _ in 0..64 {
            match self.socket.recv_from(&mut self.recv_buf) {
                Ok((n, src)) => {
                    let mut tmp = std::mem::take(&mut self.recv_buf);
                    self.ingest_datagram(&tmp[..n], src, now);
                    if tmp.len() < MAX_DISCOVERY_PACKET_BYTES + 256 {
                        tmp.resize(MAX_DISCOVERY_PACKET_BYTES + 256, 0);
                    }
                    self.recv_buf = tmp;
                }
                Err(ref e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(ref e) if e.kind() == ErrorKind::ConnectionReset => continue,
                Err(_) => break,
            }
        }
        self.prune_expired_at(now, ttl);
    }

    pub fn ingest_datagram(&mut self, bytes: &[u8], src: SocketAddr, now: Instant) {
        if bytes.len() > MAX_DISCOVERY_PACKET_BYTES {
            self.oversized_dropped += 1;
            return;
        }
        let Ok(pkt) = bincode::deserialize::<LanDiscoveryPacket>(bytes) else {
            self.malformed_dropped += 1;
            return;
        };
        if pkt.validate_compat().is_err() {
            self.incompatible_dropped += 1;
            return;
        }
        let connect_ip = match src {
            SocketAddr::V4(v4) => {
                let src_ip = *v4.ip();
                if src_ip.is_loopback() {
                    src_ip
                } else {
                    pkt.advertised_ip.unwrap_or(src_ip)
                }
            }
            SocketAddr::V6(_) => return,
        };
        self.rooms.insert(
            pkt.room_id,
            DiscoveredRoomEntry {
                room_id: pkt.room_id,
                room_name: pkt.room_name,
                connect_ip,
                game_port: pkt.host_game_port,
                player_count: pkt.player_count,
                max_players: pkt.max_players,
                available: pkt.available,
                input_delay: pkt.input_delay,
                max_prediction_window: pkt.max_prediction_window,
                last_seen: now,
            },
        );
    }

    pub fn prune_expired_at(&mut self, now: Instant, ttl: Duration) {
        self.rooms
            .retain(|_, entry| now.saturating_duration_since(entry.last_seen) <= ttl);
    }

    pub fn clear(&mut self) {
        self.rooms.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_dedup_expiry_and_filtering() {
        let mut listener = LanDiscoveryListener::bind(0).expect("ephemeral bind");
        let t0 = Instant::now();
        let src: SocketAddr = "192.168.1.55:44000".parse().unwrap();

        let pkt = LanDiscoveryPacket::new(
            0xABCD,
            "Konoha Room".into(),
            7000,
            Some(Ipv4Addr::new(192, 168, 1, 55)),
            1,
            true,
            2,
            8,
        );
        let raw = bincode::serialize(&pkt).unwrap();
        // Duplicate beacons for the same room_id collapse to 1 entry
        listener.ingest_datagram(&raw, src, t0);
        listener.ingest_datagram(&raw, src, t0 + Duration::from_millis(500));
        assert_eq!(listener.rooms.len(), 1);
        assert_eq!(listener.rooms[&0xABCD].room_name, "Konoha Room");

        // Malformed & oversized & incompatible packets are dropped cleanly
        listener.ingest_datagram(b"garbage", src, t0);
        assert_eq!(listener.malformed_dropped, 1);

        let oversized = vec![0u8; MAX_DISCOVERY_PACKET_BYTES + 10];
        listener.ingest_datagram(&oversized, src, t0);
        assert_eq!(listener.oversized_dropped, 1);

        let mut bad_proto = pkt.clone();
        bad_proto.discovery_protocol_version += 5;
        listener.ingest_datagram(&bincode::serialize(&bad_proto).unwrap(), src, t0);
        assert_eq!(listener.incompatible_dropped, 1);
        assert_eq!(listener.rooms.len(), 1);

        // Expiry removes stale room
        listener.prune_expired_at(t0 + Duration::from_secs(6), DISCOVERY_ROOM_TTL);
        assert!(listener.rooms.is_empty());
    }

    #[test]
    fn discovery_beacon_rate_limit_and_loopback_udp() {
        let mut listener = LanDiscoveryListener::bind(0).expect("listener bind");
        let port = listener.local_addr().unwrap().port();
        let mut beacon = LanDiscoveryBeacon::bind(port).expect("beacon bind");

        let pkt =
            LanDiscoveryPacket::new(0xBEEF, "Shuangji Duel".into(), 7000, None, 1, true, 2, 8);
        assert!(beacon.maybe_send(&pkt).unwrap());
        // Immediate second send must be rate-limited
        assert!(!beacon.maybe_send(&pkt).unwrap());
        assert_eq!(beacon.packets_sent, 1);

        std::thread::sleep(Duration::from_millis(20));
        listener.poll_and_prune(DISCOVERY_ROOM_TTL);
        assert_eq!(listener.rooms.len(), 1);
        let entry = &listener.rooms[&0xBEEF];
        assert_eq!(entry.game_port, 7000);
        assert_eq!(entry.connect_ip, Ipv4Addr::LOCALHOST);
    }
}
