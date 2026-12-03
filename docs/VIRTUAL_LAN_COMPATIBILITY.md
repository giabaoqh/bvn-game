# Virtual LAN Compatibility Guide — Phase 5C-4

Implementation: [src/netcode/connection_fallback.rs](../src/netcode/connection_fallback.rs), [src/netcode/net_diag.rs](../src/netcode/net_diag.rs)

---

## 1. Non-Intrusive Support Policy

BVN Native Online supports Virtual LAN adapters that the **user has already configured outside the game**:
- **Passively enumerates local adapters** via `enumerate_local_ipv4_interfaces()` (`parse_linux_ip_addr_output` on Linux; `parse_windows_ipconfig_output` / OS tools on Windows).
- **Never** auto-installs Tailscale, ZeroTier, or WireGuard; **never** invokes `sudo`; **never** edits OS routing tables, firewall rules, or router UPnP/port-forwarding; **never** scans IPs outside the user-confirmed session.
- **Presence != Reachability**: Detecting an adapter (`wg0`, `tailscale0`, `zt*`, `tap*`) only allows binding to that adapter IPv4; actual connectivity and peer identity are always proven via ICE + `Noise_XX` mutual public-key pinning before entering `RoomLobby`.

---

## 2. Evaluation of External Fallback Options (Official Architecture & Current Limits)

| Solution | Linux & Windows Support | Direct P2P & Relay Behavior | Accounts & Maintenance | Free-Tier Limits (Verified from Official Overview) | Required In-Game Cost |
|---|---|---|---|---|---|
| **Tailscale** | Native clients for both Linux and Windows 10/11 | WireGuard UDP P2P + NAT traversal; encrypted DERP fallback relays when P2P blocked | Third-party identity account required on Tailscale control plane; user manages externally | Personal tier \$0 for individual non-commercial use (up to 6 users, unlimited user devices, up to 50 tagged resources, 3 ACL groups) | **\$0 in game** (user optional external setup; subject to Tailscale's terms) |
| **ZeroTier** | Native ZeroTier One agents for Linux and Windows 10/11 | UDP hole punching P2P + distributed root relay fallback (Salsa20/Poly1305 E2EE) | Account & Network ID on ZeroTier Central required unless self-hosting controllers | Personal Free plan \$0 for personal non-commercial use (up to 10 devices, 1 network, 1 admin) | **\$0 in game** (user optional external setup; subject to ZeroTier's terms) |
| **Self-Hosted WireGuard** | Kernel module in Linux (>= 5.6) & official Windows NT kernel driver | Pure UDP P2P when reachable; hub-and-spoke requires a reachable public IP node ("bounce"/relay VPS) + `PersistentKeepalive = 25` | No third-party account; user owns keys & static endpoints; requires public host if NAT+NAT hub-and-spoke | Fully open-source software (\$0 license); cloud VPS compute/egress if relaying behind symmetric NATs | **\$0 in game** (user provides endpoint if relaying) |
| **Managed / Self-Hosted TURN (`coturn`)** | Cross-platform protocol (RFC 8656 UDP/TCP/TLS relay) | Relays 100% of traffic through relay server (`+4` to `+36` bytes framing overhead) | User/hoster operates server + short/long-term auth credentials | Free public TURN trials typically enforce tight data caps (e.g. 20–50 GB/mo) with no SLA; self-hosted VPS pays outbound egress bandwidth | Not bundled (`Relay fallback: not configured`) |

> **Important**: Third-party free tiers are controlled by external providers, may change at any time, and are **never** guaranteed permanently free or embedded via in-game APIs. If no virtual adapter is present, BVN Native Online displays neutral instructions (`no_virtual_adapter_guidance()`).
