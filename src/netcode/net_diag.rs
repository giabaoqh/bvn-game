//! Physical LAN IPv4 interface enumeration, multi-adapter/VPN diagnostics,
//! live Connection Diagnostics snapshot, and local privacy-safe JSON/TXT export.
//!
//! Never executes `sudo`, never modifies OS firewall/router/network config, and
//! never transmits diagnostic reports over the network.

use crate::netcode::udp_transport::UdpSocketCounters;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum InterfaceKind {
    Ethernet,
    Wifi,
    OtherLan,
    VirtualOrVpn,
    Loopback,
}

impl InterfaceKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ethernet => "Ethernet",
            Self::Wifi => "Wi-Fi",
            Self::OtherLan => "LAN",
            Self::VirtualOrVpn => "Virtual/VPN",
            Self::Loopback => "Loopback",
        }
    }

    pub fn is_physical_lan(self) -> bool {
        matches!(self, Self::Ethernet | Self::Wifi | Self::OtherLan)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanInterfaceCandidate {
    pub name: String,
    pub ip: Ipv4Addr,
    pub kind: InterfaceKind,
    pub preferred: bool,
}

pub fn classify_interface_name(name: &str, ip: Ipv4Addr) -> InterfaceKind {
    let lower = name.to_ascii_lowercase();
    if ip.is_loopback() || lower == "lo" || lower.contains("loopback") {
        return InterfaceKind::Loopback;
    }
    let vpn_or_virt_tokens = [
        "warp",
        "cloudflare",
        "tun",
        "tap",
        "wg",
        "wireguard",
        "tailscale",
        "waydroid",
        "docker",
        "br-",
        "virbr",
        "veth",
        "vmnet",
        "vbox",
        "virtual",
        "zerotier",
        "hamachi",
        "nordlynx",
        "proton",
        "utun",
        "wsl",
        "hyper-v",
    ];
    if vpn_or_virt_tokens.iter().any(|tok| lower.contains(tok)) {
        return InterfaceKind::VirtualOrVpn;
    }
    // Check carrier-grade / CGNAT / WARP / common virtual ranges when adapter name is ambiguous
    let octets = ip.octets();
    if octets[0] == 172 && octets[1] == 16 && lower.is_empty() {
        return InterfaceKind::VirtualOrVpn;
    }
    if lower.starts_with("wl")
        || lower.contains("wlan")
        || lower.contains("wi-fi")
        || lower.contains("wifi")
        || lower.contains("wireless")
    {
        return InterfaceKind::Wifi;
    }
    if lower.starts_with("en") || lower.starts_with("eth") || lower.contains("ethernet") {
        return InterfaceKind::Ethernet;
    }
    InterfaceKind::OtherLan
}

/// Parse `ip -o -4 addr show` lines into structured interface candidates.
pub fn parse_linux_ip_addr_output(stdout: &str) -> Vec<LanInterfaceCandidate> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for line in stdout.lines() {
        // Format: "3: wlp0s20f3    inet 192.168.1.56/24 brd ..."
        let parts: Vec<&str> = line.split_whitespace().collect();
        let Some(inet_pos) = parts.iter().position(|&p| p == "inet") else {
            continue;
        };
        if parts.len() <= inet_pos + 1 || parts.len() < 2 {
            continue;
        }
        let ifname = parts[1].trim_end_matches(':').to_string();
        let ip_part = parts[inet_pos + 1].split('/').next().unwrap_or("");
        let Ok(ip) = ip_part.parse::<Ipv4Addr>() else {
            continue;
        };
        if ip.is_unspecified() || !seen.insert((ifname.clone(), ip)) {
            continue;
        }
        let kind = classify_interface_name(&ifname, ip);
        out.push(LanInterfaceCandidate {
            name: ifname,
            ip,
            kind,
            preferred: false,
        });
    }
    rank_and_mark_preferred(&mut out);
    out
}

/// Parse Windows `ipconfig` output into IPv4 interface candidates.
pub fn parse_windows_ipconfig_output(stdout: &str) -> Vec<LanInterfaceCandidate> {
    let mut current_adapter = String::new();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if !line.starts_with(' ') && trimmed.ends_with(':') {
            current_adapter = trimmed.trim_end_matches(':').to_string();
            continue;
        }
        if let Some(pos) = trimmed.find("IPv4") {
            let after_colon = trimmed[pos..].split(':').nth(1).unwrap_or("").trim();
            let ip_clean = after_colon.trim_end_matches("(Preferred)").trim();
            if let Ok(ip) = ip_clean.parse::<Ipv4Addr>() {
                if !ip.is_unspecified() && seen.insert((current_adapter.clone(), ip)) {
                    let kind = classify_interface_name(&current_adapter, ip);
                    out.push(LanInterfaceCandidate {
                        name: current_adapter.clone(),
                        ip,
                        kind,
                        preferred: false,
                    });
                }
            }
        }
    }
    rank_and_mark_preferred(&mut out);
    out
}

fn rank_and_mark_preferred(list: &mut [LanInterfaceCandidate]) {
    list.sort_by_key(|c| (c.kind, c.ip.octets()));
    let mut marked = false;
    for item in list.iter_mut() {
        if !marked && item.kind.is_physical_lan() && !item.ip.is_link_local() {
            item.preferred = true;
            marked = true;
        } else {
            item.preferred = false;
        }
    }
}

/// Probe routing table via non-sending UDP `connect()` fallback for platforms where
/// interface listing tools are absent.
fn probe_route_fallback() -> Option<LanInterfaceCandidate> {
    for probe in [
        "192.168.1.1:80",
        "192.168.0.1:80",
        "10.0.0.1:80",
        "172.16.0.1:80",
    ] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(probe).is_ok() {
                if let Ok(SocketAddr::V4(v4)) = sock.local_addr() {
                    let ip = *v4.ip();
                    if !ip.is_loopback() && !ip.is_unspecified() && !ip.is_link_local() {
                        return Some(LanInterfaceCandidate {
                            name: "route-probe".to_string(),
                            ip,
                            kind: InterfaceKind::OtherLan,
                            preferred: true,
                        });
                    }
                }
            }
        }
    }
    None
}

/// Enumerate local IPv4 addresses without root privileges cleanly across Linux and Windows.
pub fn enumerate_local_ipv4_interfaces() -> Vec<LanInterfaceCandidate> {
    let mut list = Vec::new();
    #[cfg(target_os = "linux")]
    if let Ok(out) = Command::new("ip")
        .args(["-o", "-4", "addr", "show"])
        .output()
    {
        if out.status.success() {
            list = parse_linux_ip_addr_output(&String::from_utf8_lossy(&out.stdout));
        }
    }
    #[cfg(target_os = "windows")]
    if let Ok(out) = Command::new("ipconfig").output() {
        if out.status.success() {
            list = parse_windows_ipconfig_output(&String::from_utf8_lossy(&out.stdout));
        }
    }
    if list.is_empty() {
        if let Some(cand) = probe_route_fallback() {
            list.push(cand);
        }
        list.push(LanInterfaceCandidate {
            name: "lo".to_string(),
            ip: Ipv4Addr::LOCALHOST,
            kind: InterfaceKind::Loopback,
            preferred: false,
        });
        rank_and_mark_preferred(&mut list);
    }
    list
}

pub fn select_preferred_lan_ip(list: &[LanInterfaceCandidate]) -> Option<Ipv4Addr> {
    list.iter()
        .find(|c| c.preferred)
        .or_else(|| list.iter().find(|c| c.kind.is_physical_lan()))
        .map(|c| c.ip)
}

pub fn detect_adapter_warnings(list: &[LanInterfaceCandidate]) -> Vec<String> {
    let mut warnings = Vec::new();
    let physical: Vec<&LanInterfaceCandidate> =
        list.iter().filter(|c| c.kind.is_physical_lan()).collect();
    let vpn: Vec<&LanInterfaceCandidate> = list
        .iter()
        .filter(|c| c.kind == InterfaceKind::VirtualOrVpn)
        .collect();

    if physical.is_empty() {
        warnings.push(
            "No physical Ethernet/Wi-Fi LAN IPv4 active (only Loopback/Virtual found; check adapter connection)."
                .to_string(),
        );
    } else if physical.len() > 1 {
        let names: Vec<String> = physical
            .iter()
            .map(|c| format!("{} ({})", c.name, c.ip))
            .collect();
        warnings.push(format!(
            "Multiple active LAN adapters [{}] — prefer Ethernet when both peers share a wired switch.",
            names.join(", ")
        ));
    }

    if !vpn.is_empty() {
        let names: Vec<String> = vpn
            .iter()
            .map(|c| format!("{} ({})", c.name, c.ip))
            .collect();
        warnings.push(format!(
            "Virtual/VPN adapters detected [{}] — do NOT share VPN/virtual IP for local LAN; use your Wi-Fi/Ethernet IP.",
            names.join(", ")
        ));
    }
    warnings
}

/// Non-sensitive STUN/ICE/Noise/Signaling diagnostics for Phase 5C-2 & 5C-3 local export.
/// Never stores private keys, full Invite/Reply codes, ICE passwords/ufrag, or session secrets.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InternetIceDiagnostics {
    #[serde(default)]
    pub signaling_state: String,
    #[serde(default)]
    pub connection_generation: u32,
    #[serde(default)]
    pub invite_expiration_status: String,
    #[serde(default)]
    pub gathering_duration_ms: Option<u64>,
    #[serde(default)]
    pub candidate_count: usize,
    #[serde(default)]
    pub network_scope: String,
    pub gathering_state: String,
    pub stun_status: String,
    pub candidate_types: Vec<String>,
    pub pair_check_status: String,
    pub ice_role: String,
    pub selected_transport_path: String,
    pub connection_establishment_ms: Option<u64>,
    pub direct_connection_available: bool,
    pub noise_auth_status: String,
    pub stun_rtt_ms: Option<u64>,
    pub packet_loss_pct_x100: Option<u32>,
    pub prediction_stalls: u32,
    #[serde(default)]
    pub attempted_paths: Vec<String>,
    #[serde(default)]
    pub interface_type: String,
    #[serde(default)]
    pub fallback_availability: String,
    #[serde(default)]
    pub failure_category: String,
    #[serde(default)]
    pub connection_duration_ms: Option<u64>,
    #[serde(default)]
    pub interruption_count: u32,
    #[serde(default)]
    pub recovery_duration_ms: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionDiagnosticsReport {
    pub local_ipv4_addresses: Vec<LanInterfaceCandidate>,
    pub adapter_warnings: Vec<String>,
    pub selected_bind_address: String,
    pub local_udp_port: Option<u16>,
    pub remote_endpoint: Option<String>,
    pub socket_state: String,
    pub handshake_status: String,
    pub lobby_state: String,
    pub ggrs_session_state: String,
    pub rtt_ms: Option<u128>,
    pub packet_counters: DiagnosticPacketCounters,
    pub invalid_packet_counters: InvalidPacketCounters,
    pub current_frame: i32,
    pub confirmed_frame: i32,
    pub prediction_window: usize,
    #[serde(default)]
    pub rollback_count: u64,
    pub max_rollback_distance: u32,
    pub desync_count: u64,
    #[serde(default)]
    pub input_delay_frames: Option<usize>,
    #[serde(default)]
    pub internet_ice: Option<InternetIceDiagnostics>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticPacketCounters {
    pub udp_packets_sent: u64,
    pub udp_packets_received: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvalidPacketCounters {
    pub udp_malformed: u64,
    pub udp_filtered: u64,
    pub udp_oversized: u64,
    pub discovery_malformed: u64,
    pub discovery_incompatible: u64,
    pub discovery_oversized: u64,
}

impl From<&UdpSocketCounters> for DiagnosticPacketCounters {
    fn from(c: &UdpSocketCounters) -> Self {
        Self {
            udp_packets_sent: c.packets_sent,
            udp_packets_received: c.packets_received,
        }
    }
}

impl ConnectionDiagnosticsReport {
    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("diagnostics json encode: {e}"))
    }

    pub fn to_human_txt(&self) -> String {
        let mut lines = Vec::new();
        lines.push("=== BVN Native Online — Connection Diagnostics ===".to_string());
        lines.push("Local IPv4 Interfaces:".to_string());
        for c in &self.local_ipv4_addresses {
            lines.push(format!(
                "  - {} [{}]: {}{}",
                c.name,
                c.kind.label(),
                c.ip,
                if c.preferred { " *PREFERRED*" } else { "" }
            ));
        }
        if !self.adapter_warnings.is_empty() {
            lines.push("Adapter Notes:".to_string());
            for w in &self.adapter_warnings {
                lines.push(format!("  ! {w}"));
            }
        }
        lines.push(format!(
            "Selected Bind Address: {}",
            self.selected_bind_address
        ));
        lines.push(format!(
            "Local UDP Port: {}",
            self.local_udp_port
                .map(|p| p.to_string())
                .unwrap_or_else(|| "Unbound".into())
        ));
        lines.push(format!(
            "Remote Endpoint: {}",
            self.remote_endpoint.as_deref().unwrap_or("None")
        ));
        lines.push(format!("Socket State: {}", self.socket_state));
        lines.push(format!("Handshake Status: {}", self.handshake_status));
        lines.push(format!("Lobby State: {}", self.lobby_state));
        lines.push(format!("GGRS Session State: {}", self.ggrs_session_state));
        lines.push(format!(
            "RTT (ms): {}",
            self.rtt_ms
                .map(|ms| ms.to_string())
                .unwrap_or_else(|| "N/A".into())
        ));
        lines.push(format!(
            "Packet Counters: sent={} recv={}",
            self.packet_counters.udp_packets_sent, self.packet_counters.udp_packets_received
        ));
        lines.push(format!(
            "Invalid Counters: malformed={} filtered={} oversized={} | disc_mal={} disc_incompat={} disc_big={}",
            self.invalid_packet_counters.udp_malformed,
            self.invalid_packet_counters.udp_filtered,
            self.invalid_packet_counters.udp_oversized,
            self.invalid_packet_counters.discovery_malformed,
            self.invalid_packet_counters.discovery_incompatible,
            self.invalid_packet_counters.discovery_oversized,
        ));
        lines.push(format!(
            "Frames & Rollback: cur={} confirmed={} pred_win={} rollbacks={} max_dist={} desyncs={}",
            self.current_frame,
            self.confirmed_frame,
            self.prediction_window,
            self.rollback_count,
            self.max_rollback_distance,
            self.desync_count
        ));
        if let Some(ref ice) = self.internet_ice {
            lines.push("Internet STUN/ICE Diagnostics:".to_string());
            if !ice.signaling_state.is_empty() || ice.connection_generation > 0 {
                lines.push(format!(
                    "  Signaling: {} (gen={}) | Expiry: {} | Scope: {}",
                    if ice.signaling_state.is_empty() {
                        "N/A"
                    } else {
                        ice.signaling_state.as_str()
                    },
                    ice.connection_generation,
                    if ice.invite_expiration_status.is_empty() {
                        "N/A"
                    } else {
                        ice.invite_expiration_status.as_str()
                    },
                    if ice.network_scope.is_empty() {
                        "Unspecified"
                    } else {
                        ice.network_scope.as_str()
                    }
                ));
            }
            lines.push(format!(
                "  Gathering: {} (ms={}) | STUN: {} (RTT={})",
                ice.gathering_state,
                ice.gathering_duration_ms
                    .map(|m| m.to_string())
                    .unwrap_or_else(|| "N/A".into()),
                ice.stun_status,
                ice.stun_rtt_ms
                    .map(|m| format!("{m}ms"))
                    .unwrap_or_else(|| "N/A".into())
            ));
            lines.push(format!(
                "  Candidates (count={}): [{}] | ICE Role: {} | Pair Checks: {}",
                ice.candidate_count,
                ice.candidate_types.join(", "),
                ice.ice_role,
                ice.pair_check_status
            ));
            lines.push(format!(
                "  Selected Path: {} | Direct Available: {} | Connect ms: {}",
                ice.selected_transport_path,
                ice.direct_connection_available,
                ice.connection_establishment_ms
                    .map(|m| m.to_string())
                    .unwrap_or_else(|| "N/A".into())
            ));
            lines.push(format!(
                "  Noise Auth: {} | Loss: {} | Prediction Stalls: {}",
                ice.noise_auth_status,
                ice.packet_loss_pct_x100
                    .map(|p| format!("{:.2}%", p as f32 / 100.0))
                    .unwrap_or_else(|| "N/A".into()),
                ice.prediction_stalls
            ));
            if !ice.attempted_paths.is_empty()
                || !ice.fallback_availability.is_empty()
                || !ice.failure_category.is_empty()
                || ice.interruption_count > 0
            {
                lines.push(format!(
                    "  Attempted Paths: [{}] | Interface: {} | Failure: {}",
                    if ice.attempted_paths.is_empty() {
                        "DirectICE".to_string()
                    } else {
                        ice.attempted_paths.join(", ")
                    },
                    if ice.interface_type.is_empty() {
                        "Auto/Default"
                    } else {
                        ice.interface_type.as_str()
                    },
                    if ice.failure_category.is_empty() {
                        "None"
                    } else {
                        ice.failure_category.as_str()
                    }
                ));
                lines.push(format!(
                    "  Fallback: {} | Duration(ms): {} | Interruptions: {} | Recovery(ms): {}",
                    if ice.fallback_availability.is_empty() {
                        "Relay fallback: not configured"
                    } else {
                        ice.fallback_availability.as_str()
                    },
                    ice.connection_duration_ms
                        .map(|d| d.to_string())
                        .unwrap_or_else(|| "N/A".into()),
                    ice.interruption_count,
                    ice.recovery_duration_ms
                        .map(|d| d.to_string())
                        .unwrap_or_else(|| "N/A".into()),
                ));
            }
        }
        if let Some(d) = self.input_delay_frames {
            lines.push(format!(
                "Input Delay (player config): {d} frames (distinct from network RTT)"
            ));
        }
        lines.join("\n")
    }

    pub fn export_to_dir(&self, dir: &Path) -> Result<(PathBuf, PathBuf), String> {
        fs::create_dir_all(dir)
            .map_err(|e| format!("failed to create diagnostics dir {}: {e}", dir.display()))?;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let json_path = dir.join(format!("connection_diag_{ts}.json"));
        let txt_path = dir.join(format!("connection_diag_{ts}.txt"));
        fs::write(&json_path, self.to_json_pretty()?)
            .map_err(|e| format!("write {}: {e}", json_path.display()))?;
        fs::write(&txt_path, self.to_human_txt())
            .map_err(|e| format!("write {}: {e}", txt_path.display()))?;
        Ok((json_path, txt_path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_linux_interfaces_and_prioritizes_physical_over_vpn() {
        let sample = "\
1: lo    inet 127.0.0.1/8 scope host lo
3: wlp0s20f3    inet 192.168.1.56/24 brd 192.168.1.255 scope global wlp0s20f3
4: CloudflareWARP    inet 172.16.0.2/32 scope global CloudflareWARP
5: waydroid0    inet 192.168.240.1/24 brd 192.168.240.255 scope global waydroid0
";
        let list = parse_linux_ip_addr_output(sample);
        assert_eq!(list.len(), 4);
        assert_eq!(
            select_preferred_lan_ip(&list),
            Some(Ipv4Addr::new(192, 168, 1, 56))
        );
        assert_eq!(list[0].kind, InterfaceKind::Wifi);
        let warns = detect_adapter_warnings(&list);
        assert!(warns.iter().any(|w| w.contains("CloudflareWARP")));
    }

    #[test]
    fn parses_windows_ipconfig_and_prefers_ethernet() {
        let sample = "\
Wireless LAN adapter Wi-Fi:\n\
   IPv4 Address. . . . . . . . . . . : 192.168.1.44(Preferred)\n\
Ethernet adapter Ethernet:\n\
   IPv4 Address. . . . . . . . . . . : 192.168.1.10(Preferred)\n\
";
        let list = parse_windows_ipconfig_output(sample);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].kind, InterfaceKind::Ethernet);
        assert_eq!(
            select_preferred_lan_ip(&list),
            Some(Ipv4Addr::new(192, 168, 1, 10))
        );
    }

    #[test]
    fn diagnostics_report_exports_clean_json_and_txt() {
        let rep = ConnectionDiagnosticsReport {
            selected_bind_address: "0.0.0.0:7000".into(),
            local_udp_port: Some(7000),
            socket_state: "Bound Non-Blocking".into(),
            handshake_status: "Idle".into(),
            lobby_state: "InLobby".into(),
            ggrs_session_state: "Inactive".into(),
            prediction_window: 8,
            ..Default::default()
        };
        let dir = std::env::temp_dir().join(format!("bvn_diag_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (jp, tp) = rep.export_to_dir(&dir).expect("export diagnostics");
        assert!(jp.is_file());
        assert!(tp.is_file());
        let txt = fs::read_to_string(&tp).unwrap();
        assert!(txt.contains("Selected Bind Address: 0.0.0.0:7000"));
        let _ = fs::remove_dir_all(&dir);
    }
}
