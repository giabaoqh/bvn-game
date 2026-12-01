//! In-memory simulated network transport for testing GGRS rollback under
//! delay, jitter, packet loss, and out-of-order delivery without real sockets.

use crate::netcode::internet_transport::DatagramIo;
use crate::netcode::rollback::NetPeerId;
use crate::netcode::udp_transport::LanTransportError;
use ggrs::{Message, NonBlockingSocket};
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct NetworkConditionProfile {
    pub name: &'static str,
    pub base_delay_ms: u64,
    pub jitter_ms: u64,
    pub packet_loss_pct: u8,
    pub reorder_pct: u8,
    pub duplicate_pct: u8,
    pub blackout_window_ms: Option<(u64, u64)>,
}

impl NetworkConditionProfile {
    pub const ZERO_LATENCY: Self = Self {
        name: "ZeroLatency",
        base_delay_ms: 0,
        jitter_ms: 0,
        packet_loss_pct: 0,
        reorder_pct: 0,
        duplicate_pct: 0,
        blackout_window_ms: None,
    };

    pub const LOW_LATENCY: Self = Self {
        name: "LowLatency",
        base_delay_ms: 25,
        jitter_ms: 5,
        packet_loss_pct: 0,
        reorder_pct: 0,
        duplicate_pct: 0,
        blackout_window_ms: None,
    };

    pub const MEDIUM_JITTER: Self = Self {
        name: "MediumJitter",
        base_delay_ms: 45,
        jitter_ms: 25,
        packet_loss_pct: 3,
        reorder_pct: 8,
        duplicate_pct: 0,
        blackout_window_ms: None,
    };

    pub const HIGH_LOSS_REORDER: Self = Self {
        name: "HighLossReorder",
        base_delay_ms: 75,
        jitter_ms: 40,
        packet_loss_pct: 10,
        reorder_pct: 18,
        duplicate_pct: 0,
        blackout_window_ms: None,
    };

    pub const fn custom(
        name: &'static str,
        base_delay_ms: u64,
        jitter_ms: u64,
        packet_loss_pct: u8,
        reorder_pct: u8,
        duplicate_pct: u8,
        blackout_window_ms: Option<(u64, u64)>,
    ) -> Self {
        Self {
            name,
            base_delay_ms,
            jitter_ms,
            packet_loss_pct,
            reorder_pct,
            duplicate_pct,
            blackout_window_ms,
        }
    }
}

#[derive(Clone, Debug)]
struct InFlightPacket {
    from: NetPeerId,
    to: NetPeerId,
    deliver_at_ms: u64,
    seq: u64,
    msg: Message,
}

struct HubInner {
    now_ms: u64,
    rng_state: u64,
    next_seq: u64,
    profile: NetworkConditionProfile,
    in_flight: Vec<InFlightPacket>,
    delivered_0: VecDeque<(NetPeerId, Message)>,
    delivered_1: VecDeque<(NetPeerId, Message)>,
    pub packets_sent: u64,
    pub packets_dropped: u64,
    pub packets_reordered: u64,
    pub packets_duplicated: u64,
}

impl HubInner {
    fn next_u64(&mut self) -> u64 {
        self.rng_state = self.rng_state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn flush_due(&mut self) {
        let now = self.now_ms;
        let mut due = Vec::new();
        let mut pending = Vec::with_capacity(self.in_flight.len());
        for pkt in self.in_flight.drain(..) {
            if pkt.deliver_at_ms <= now {
                due.push(pkt);
            } else {
                pending.push(pkt);
            }
        }
        self.in_flight = pending;
        due.sort_by_key(|p| (p.deliver_at_ms, p.seq));
        for pkt in due {
            match pkt.to.0 {
                0 => self.delivered_0.push_back((pkt.from, pkt.msg)),
                _ => self.delivered_1.push_back((pkt.from, pkt.msg)),
            }
        }
    }
}

/// Shared deterministic hub connecting two `SimulatedPeerSocket`s.
#[derive(Clone)]
pub struct SimulatedNetworkHub {
    inner: Arc<Mutex<HubInner>>,
}

impl SimulatedNetworkHub {
    pub fn new(profile: NetworkConditionProfile, seed: u64) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HubInner {
                now_ms: 0,
                rng_state: seed ^ 0x243f6a8885a308d3,
                next_seq: 0,
                profile,
                in_flight: Vec::new(),
                delivered_0: VecDeque::new(),
                delivered_1: VecDeque::new(),
                packets_sent: 0,
                packets_dropped: 0,
                packets_reordered: 0,
                packets_duplicated: 0,
            })),
        }
    }

    pub fn socket_for(&self, local_peer: NetPeerId) -> SimulatedPeerSocket {
        SimulatedPeerSocket {
            local_peer,
            hub: self.clone(),
        }
    }

    pub fn advance_ms(&self, delta_ms: u64) {
        let mut inner = self.inner.lock().expect("simulated hub lock poisoned");
        inner.now_ms = inner.now_ms.saturating_add(delta_ms);
        inner.flush_due();
    }

    pub fn stats_full(&self) -> (u64, u64, u64, u64) {
        let inner = self.inner.lock().expect("simulated hub lock poisoned");
        (
            inner.packets_sent,
            inner.packets_dropped,
            inner.packets_reordered,
            inner.packets_duplicated,
        )
    }

    pub fn stats(&self) -> (u64, u64, u64) {
        let inner = self.inner.lock().expect("simulated hub lock poisoned");
        (
            inner.packets_sent,
            inner.packets_dropped,
            inner.packets_reordered,
        )
    }
}

pub struct SimulatedPeerSocket {
    local_peer: NetPeerId,
    hub: SimulatedNetworkHub,
}

impl NonBlockingSocket<NetPeerId> for SimulatedPeerSocket {
    fn send_to(&mut self, msg: &Message, addr: &NetPeerId) {
        let mut inner = self.hub.inner.lock().expect("simulated hub lock poisoned");
        inner.packets_sent += 1;

        if let Some((b_start, b_end)) = inner.profile.blackout_window_ms {
            if inner.now_ms >= b_start && inner.now_ms <= b_end {
                inner.packets_dropped += 1;
                return;
            }
        }

        let loss_roll = (inner.next_u64() % 100) as u8;
        if loss_roll < inner.profile.packet_loss_pct {
            inner.packets_dropped += 1;
            return;
        }

        let jitter = if inner.profile.jitter_ms > 0 {
            inner.next_u64() % (inner.profile.jitter_ms + 1)
        } else {
            0
        };
        let reorder_roll = (inner.next_u64() % 100) as u8;
        let reorder_extra = if reorder_roll < inner.profile.reorder_pct {
            inner.packets_reordered += 1;
            18 + (inner.next_u64() % 20)
        } else {
            0
        };

        let deliver_at_ms = inner
            .now_ms
            .saturating_add(inner.profile.base_delay_ms)
            .saturating_add(jitter)
            .saturating_add(reorder_extra);
        let seq = inner.next_seq;
        inner.next_seq += 1;
        let pkt = InFlightPacket {
            from: self.local_peer,
            to: *addr,
            deliver_at_ms,
            seq,
            msg: msg.clone(),
        };
        inner.in_flight.push(pkt);

        let dup_roll = (inner.next_u64() % 100) as u8;
        if dup_roll < inner.profile.duplicate_pct {
            inner.packets_duplicated += 1;
            let dup_seq = inner.next_seq;
            inner.next_seq += 1;
            inner.in_flight.push(InFlightPacket {
                from: self.local_peer,
                to: *addr,
                deliver_at_ms: deliver_at_ms.saturating_add(8),
                seq: dup_seq,
                msg: msg.clone(),
            });
        }
        inner.flush_due();
    }

    fn receive_all_messages(&mut self) -> Vec<(NetPeerId, Message)> {
        let mut inner = self.hub.inner.lock().expect("simulated hub lock poisoned");
        inner.flush_due();
        let queue = match self.local_peer.0 {
            0 => &mut inner.delivered_0,
            _ => &mut inner.delivered_1,
        };
        queue.drain(..).collect()
    }
}

#[derive(Clone, Debug)]
struct InFlightDatagram {
    from: SocketAddr,
    to: SocketAddr,
    deliver_at_ms: u64,
    seq: u64,
    bytes: Vec<u8>,
}

struct DatagramHubInner {
    now_ms: u64,
    rng_state: u64,
    next_seq: u64,
    profile: NetworkConditionProfile,
    permanent_drop: bool,
    in_flight: Vec<InFlightDatagram>,
    delivered_a: VecDeque<(SocketAddr, Vec<u8>)>,
    delivered_b: VecDeque<(SocketAddr, Vec<u8>)>,
    addr_a: SocketAddr,
    addr_b: SocketAddr,
    pub packets_sent: u64,
    pub packets_dropped: u64,
    pub packets_reordered: u64,
    pub packets_duplicated: u64,
}

impl DatagramHubInner {
    fn next_u64(&mut self) -> u64 {
        self.rng_state = self.rng_state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn flush_due(&mut self) {
        let now = self.now_ms;
        let mut due = Vec::new();
        let mut pending = Vec::with_capacity(self.in_flight.len());
        for pkt in self.in_flight.drain(..) {
            if pkt.deliver_at_ms <= now {
                due.push(pkt);
            } else {
                pending.push(pkt);
            }
        }
        self.in_flight = pending;
        due.sort_by_key(|p| (p.deliver_at_ms, p.seq));
        for pkt in due {
            if pkt.to == self.addr_a {
                self.delivered_a.push_back((pkt.from, pkt.bytes));
            } else if pkt.to == self.addr_b {
                self.delivered_b.push_back((pkt.from, pkt.bytes));
            }
        }
    }
}

/// Shared deterministic raw-datagram simulator reusing `NetworkConditionProfile`
/// so real `SecurePeerTransport` (Noise + ChaCha20Poly1305) can be tested under impairment.
#[derive(Clone)]
pub struct SimulatedDatagramHub {
    inner: Arc<Mutex<DatagramHubInner>>,
}

impl SimulatedDatagramHub {
    pub fn new(
        profile: NetworkConditionProfile,
        seed: u64,
        addr_a: SocketAddr,
        addr_b: SocketAddr,
    ) -> Self {
        Self {
            inner: Arc::new(Mutex::new(DatagramHubInner {
                now_ms: 0,
                rng_state: seed ^ 0x9e3779b97f4a7c15,
                next_seq: 0,
                profile,
                permanent_drop: false,
                in_flight: Vec::new(),
                delivered_a: VecDeque::new(),
                delivered_b: VecDeque::new(),
                addr_a,
                addr_b,
                packets_sent: 0,
                packets_dropped: 0,
                packets_reordered: 0,
                packets_duplicated: 0,
            })),
        }
    }

    pub fn endpoint_a(&self) -> SimulatedDatagramIo {
        let inner = self.inner.lock().expect("datagram hub poisoned");
        SimulatedDatagramIo {
            local_addr: inner.addr_a,
            hub: self.clone(),
        }
    }

    pub fn endpoint_b(&self) -> SimulatedDatagramIo {
        let inner = self.inner.lock().expect("datagram hub poisoned");
        SimulatedDatagramIo {
            local_addr: inner.addr_b,
            hub: self.clone(),
        }
    }

    pub fn advance_ms(&self, delta_ms: u64) {
        let mut inner = self.inner.lock().expect("datagram hub poisoned");
        inner.now_ms = inner.now_ms.saturating_add(delta_ms);
        inner.flush_due();
    }

    pub fn set_permanent_drop(&self, drop_all: bool) {
        let mut inner = self.inner.lock().expect("datagram hub poisoned");
        inner.permanent_drop = drop_all;
    }

    pub fn stats(&self) -> (u64, u64, u64, u64) {
        let inner = self.inner.lock().expect("datagram hub poisoned");
        (
            inner.packets_sent,
            inner.packets_dropped,
            inner.packets_reordered,
            inner.packets_duplicated,
        )
    }
}

pub struct SimulatedDatagramIo {
    local_addr: SocketAddr,
    hub: SimulatedDatagramHub,
}

impl DatagramIo for SimulatedDatagramIo {
    fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    fn send_datagram(&mut self, buf: &[u8], to: SocketAddr) -> Result<usize, LanTransportError> {
        let mut inner = self.hub.inner.lock().expect("datagram hub poisoned");
        inner.packets_sent += 1;
        if inner.permanent_drop {
            inner.packets_dropped += 1;
            return Ok(buf.len());
        }
        if let Some((b_start, b_end)) = inner.profile.blackout_window_ms {
            if inner.now_ms >= b_start && inner.now_ms <= b_end {
                inner.packets_dropped += 1;
                return Ok(buf.len());
            }
        }
        let loss_roll = (inner.next_u64() % 100) as u8;
        if loss_roll < inner.profile.packet_loss_pct {
            inner.packets_dropped += 1;
            return Ok(buf.len());
        }
        let jitter = if inner.profile.jitter_ms > 0 {
            inner.next_u64() % (inner.profile.jitter_ms + 1)
        } else {
            0
        };
        let reorder_roll = (inner.next_u64() % 100) as u8;
        let reorder_extra = if reorder_roll < inner.profile.reorder_pct {
            inner.packets_reordered += 1;
            18 + (inner.next_u64() % 20)
        } else {
            0
        };
        let deliver_at_ms = inner
            .now_ms
            .saturating_add(inner.profile.base_delay_ms)
            .saturating_add(jitter)
            .saturating_add(reorder_extra);
        let seq = inner.next_seq;
        inner.next_seq += 1;
        inner.in_flight.push(InFlightDatagram {
            from: self.local_addr,
            to,
            deliver_at_ms,
            seq,
            bytes: buf.to_vec(),
        });
        let dup_roll = (inner.next_u64() % 100) as u8;
        if dup_roll < inner.profile.duplicate_pct {
            inner.packets_duplicated += 1;
            let dup_seq = inner.next_seq;
            inner.next_seq += 1;
            inner.in_flight.push(InFlightDatagram {
                from: self.local_addr,
                to,
                deliver_at_ms: deliver_at_ms.saturating_add(8),
                seq: dup_seq,
                bytes: buf.to_vec(),
            });
        }
        inner.flush_due();
        Ok(buf.len())
    }

    fn recv_datagram(
        &mut self,
        buf: &mut [u8],
    ) -> Result<Option<(usize, SocketAddr)>, LanTransportError> {
        let mut inner = self.hub.inner.lock().expect("datagram hub poisoned");
        inner.flush_due();
        let queue = if self.local_addr == inner.addr_a {
            &mut inner.delivered_a
        } else {
            &mut inner.delivered_b
        };
        let Some((from, data)) = queue.pop_front() else {
            return Ok(None);
        };
        let copy_len = data.len().min(buf.len());
        buf[..copy_len].copy_from_slice(&data[..copy_len]);
        Ok(Some((data.len(), from)))
    }
}
