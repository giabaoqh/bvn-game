# LAN Room Discovery (Phase 5B-3)

## Purpose

Non-blocking UDP LAN broadcast discovery lets a second player on the same subnet find an open Host room without typing an IP address manually, while keeping a manual **Join LAN Room** fallback available at all times.

Implementation lives in [src/netcode/discovery.rs](../src/netcode/discovery.rs).

---

## Discovery Datagram (`LanDiscoveryPacket`)

- **Magic**: `BVND` (`[u8; 4]`)
- **Discovery Protocol Version**: `DISCOVERY_PROTOCOL_VERSION = 1`
- **Wire Codec**: `bincode` bounded by `MAX_DISCOVERY_PACKET_BYTES = 1024`
- **Compatibility fields checked on receive**:
  - `lobby_protocol_version` (`LOBBY_PROTOCOL_VERSION`)
  - `build_compat` (`BUILD_COMPAT_ID`)
  - `sim_version` (`MATCH_STATE_VERSION`)
  - `input_protocol_version` (`INPUT_PROTOCOL_VERSION`)
- **Room metadata**: `room_id`, `room_name`, `host_game_port`, `advertised_ip`, `player_count`, `max_players` (`2`), `available`, `input_delay`, `max_prediction_window`.

---

## Beacon & Listener Lifecycles

1. **Host Beacon (`LanDiscoveryBeacon`)**:
   - Bound to `0.0.0.0:0` with `set_nonblocking(true)` and `set_broadcast(true)`.
   - Only active while Host is inside `AppState::RoomLobby` with `advertise_discovery = true`, `player_count < 2`, and `LobbyPhase::InLobby`.
   - Rate-limited by `DISCOVERY_BEACON_MIN_INTERVAL = 500ms`.
   - Broadcasts to both `255.255.255.255:<discovery_port>` and `127.0.0.1:<discovery_port>` (so both multi-PC LAN and same-PC two-window tests work on Linux/Windows).
   - Dropped automatically when Guest joins, match negotiation starts, or exiting `AppState::RoomLobby`.

2. **Guest Listener (`LanDiscoveryListener`)**:
   - Bound non-blocking to `0.0.0.0:<discovery_port>` **only** while in `AppState::DiscoverRooms`.
   - Dropped automatically by `OnExit(AppState::DiscoverRooms)` and `cleanup_multiplayer_resources`.
   - If the discovery port is occupied (e.g. another local process already bound it on the same machine), `DiscoverRooms` reports a clear non-fatal message prompting the player to use **Manual IP Join**.

---

## Deduplication, Expiry & Security Hygiene

- **Deduplication**: Discovered rooms are keyed in a `BTreeMap<u64, DiscoveredRoomEntry>` by `room_id`. Repeated beacons update `last_seen` without duplicating list entries.
- **Expiration**: Rooms silent for longer than `DISCOVERY_ROOM_TTL = 4s` are pruned automatically.
- **Filtering**: Oversized (`> 1024` bytes), malformed, or protocol/version-incompatible packets are dropped cleanly while incrementing internal diagnostic counters (`oversized_dropped`, `malformed_dropped`, `incompatible_dropped`).
- **No Auto-Connect**: Selecting a room requires explicit user interaction (`[JOIN]` slot click), and only then initiates `LanLobbyRuntime::guest_connecting`.
- **No Firewall Modification**: The application never modifies OS firewall rules (`ufw`, `nftables`, Windows Firewall). If discovery packets are blocked by host firewall rules, open UDP ports `7000` (game) and `7070` (discovery) or use **Join LAN Room** manually.
