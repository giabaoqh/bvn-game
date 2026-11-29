# LAN Multiplayer UI & Room Flow (Phase 5B-3)

## Overview

Phase 5B-3 enables full native **Online Multiplayer -> LAN Rooms** directly from the game UI (`MainMenu`) without requiring CLI flags, while preserving Local Multiplayer, Training Mode, `--synctest`, `--rollback-test`, and `--lan-host --gui` / `--lan-join --gui`.

Code lives in [src/ui/multiplayer.rs](../src/ui/multiplayer.rs) and [src/ui/menus.rs](../src/ui/menus.rs).

---

## Navigation State Machine

```text
AppState::MainMenu
 └─ "ONLINE MULTIPLAYER" ──▶ AppState::MultiplayerMenu
                              ├─ Host LAN Room      ──▶ HostRoom     ──▶ RoomLobby ──▶ MatchLoading ──▶ InMatch ──▶ MatchResult
                              ├─ Join LAN Room      ──▶ JoinRoom     ──▶ RoomLobby ──────────────────────────────▲
                              ├─ Discover LAN Rooms ──▶ DiscoverRooms ─▶ JoinRoom (clicks room -> manual confirm/dial)
                              ├─ Network Settings   ──▶ NetworkSettings
                              └─ Internet P2P       ──▶ [DISABLED] ("Coming Soon" — never fake-connects)
```

---

## Distinguishing IP Addresses

To prevent common LAN setup mistakes across Linux (`Wayland` / `Niri`) and Windows:

| Concept | Meaning | When Used |
|---|---|---|
| **Bind Address** (`0.0.0.0:7000` vs `127.0.0.1:7000`) | Local network interfaces the Host listens on | Host LAN Room (`BindMode::AllInterfaces` or `BindMode::LocalhostOnly`) |
| **Detected Local LAN IPv4** (e.g. `192.168.1.42`) | Non-loopback IPv4 found via local UDP route probe | Shown on Host LAN Room & Room Lobby (`Copy Share Address`) so a second PC can connect |
| **Loopback IP** (`127.0.0.1`) | Same-machine testing across two local windows | Join IP when running Host + Guest on the same computer |

Joining `0.0.0.0` is explicitly rejected by `validate_join_room_form` with a clear error message.

---

## Host LAN Room (`AppState::HostRoom`)

- Editable **Room Name** (max 28 ASCII chars, non-empty) and **Listen Port** (default from `NetworkSettingsConfig.default_lan_port`, validated `1024..=65535`).
- Toggle **Bind Mode** (`0.0.0.0` All LAN Interfaces vs `127.0.0.1` Loopback Only).
- Cycle **Input Delay** (`0`, `2`, `4` frames) and **Max Prediction Window** (`4`, `6`, `8` frames).
- Toggle **LAN Discovery Advertise** (`ON` / `OFF`).
- **Copy Share Address** copies `<detected_lan_ip_or_127.0.0.1>:<port>` using OS clipboard utilities (`wl-copy`/`xclip`/`xsel` on Linux, `clip` on Windows).
- **Create Room** binds `LanUdpSocket`; bind errors (e.g. `AddrInUse`) are shown on-screen without crashing.

---

## Join LAN Room (`AppState::JoinRoom`)

- Editable **Host IPv4**, **Host Port**, and **Local Bind Port** (`0` for ephemeral OS port, or `1024..=65535`).
- Supports `Ctrl+V` / **Paste IP[:Port]** (`parse_ipv4_port_paste` accepts `192.168.1.42:7000` or `192.168.1.42`) and a **Fill Same-PC Localhost (`127.0.0.1`)** shortcut.
- Non-blocking connection attempt displays live elapsed time and supports **Cancel Connection** (`Esc` or button), cleanly dropping the socket.

---

## Room Lobby (`AppState::RoomLobby`)

- **P1 Host Card** (left) & **P2 Guest Card** (right) with live **Character Portrait**, resolved **Fighter Name**, **Assist**, and **`READY` / `NOT READY`** status badge.
- Header shows Room Name, Local Role, Connection status (`1/2 WAITING FOR GUEST` / `2/2 CONNECTED`), Live **RTT (ms)**, and Share IP.
- **Role-scoped controls**:
  - Host controls P1 Character (concrete / synced Random), P1 Assist, Stage, and Round Rules (`time_secs`, `wins_to_win`).
  - Guest controls P2 Character (concrete / synced Random) and P2 Assist.
- **Start Match** stays disabled until Guest is connected, versions match, and **both players are READY**.

---

## Post-Match Consensus (`AppState::MatchResult`)

When returning from a LAN Room match (`LanActiveRoomMeta` active):
- `REMATCH (NEEDS BOTH)` requires **both Host and Guest** to vote `Rematch`; neither peer can unilaterally reset simulation. Once both agree, a fresh `session_id` is allocated and both transition cleanly through `MatchLoading` into a new `P2PSession`.
- `RETURN TO ROOM LOBBY` transitions peers back to `RoomLobby` preserving the room and connection, with Ready reset.
- `LEAVE ROOM` / `MAIN MENU` transmits `LeaveRoom`, cleans up sockets and match entities/HUD, and returns cleanly.
