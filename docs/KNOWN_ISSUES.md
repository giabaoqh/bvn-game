# BVN Native Online — Known Issues & Environment Boundaries

This document distinguishes cleanly between verified software behavior, external network limits, unconfigured zero-cost components, and pending manual/hardware acceptances.

---

## 1. Network & NAT Limits (By Design / Physics)

- **Symmetric NAT / Strict Carrier-Grade NAT (CGNAT)**:
  - Direct UDP ICE hole punching cannot traverse certain Symmetric NAT or firewall setups without a relay. In those environments, BVN Native Online transitions honestly to `InternetFallback` (`"Unable to establish a direct connection."`) where you can switch network adapters or confirm a user-managed Virtual LAN (`WireGuard` / `Tailscale` / `ZeroTier`).
- **NAT Port Expiration During Long Manual Code Exchanges**:
  - If a router expires or rebinds a UDP mapping while waiting >120s for a friend's Reply Code, STUN keepalives detect the change (`NatMappingExpired`) cleanly instead of silently failing later. Click **Reset Invite** to generate fresh credentials on the new mapping.
- **No Automatic STUN Probing Without Consent**:
  - Public IP/port discovery requires explicit user opt-in (`STUN Enabled` + `STUN Consent`) in `Network Settings` or `Advanced Settings`. Wait-time local/LAN testing works without contacting external servers.

## 2. Unconfigured Zero-Server-Cost Features

- **TURN / Packet Relay**:
  - `RELAY_FALLBACK_STATUS_MSG = "Relay fallback: not configured"`. No centralized TURN server or paid relay infrastructure exists in this preview because server operating cost must remain strictly **0**.
- **Public Lobby / Matchmaking Directory**:
  - LAN rooms use local UDP broadcast only; Internet P2P uses out-of-band Host Invite / Guest Reply codes shared over any chat app.

## 3. Windowing & Desktop Platform Notes

- **Wayland / Niri Exclusive Fullscreen**:
  - Bevy `0.20.1` / `winit` reports that Wayland compositors (including Niri) do not expose client-controlled exclusive display mode switching (`WindowDisplayMode::Fullscreen` falls back to borderless fullscreen matching output geometry on Wayland, whereas `WindowMode::Fullscreen` selects monitor video mode on X11 / Windows). Both `BorderlessFullscreen` and `Fullscreen` are exposed in `Settings`.
- **Linux Clipboard Utilities (`wl-copy` / `wl-paste` / `xclip` / `xsel`)**:
  - Minimal Linux installs without `wl-clipboard` (Wayland) or `xclip`/`xsel` (X11) automatically fall back to `.txt` file Export/Import (`internet_invite_code.txt` / `internet_reply_code.txt` under `$XDG_CONFIG_HOME/bvn-native/diagnostics/`), overwritten and deleted after connection/cancel.
- **SWF Bitmap Font Glyph Set**:
  - `generated/ui/font1.json` covers standard ASCII / Romanized labels cleanly (`87` glyphs); UTF-8 CJK bundle names are normalized to ASCII display labels via `sanitize_ui_name()`.

## 4. Roster & Gameplay Parity Gaps (Updated Phase 6A-5.4)

- Phase 6A-5.4 completed the final playable fighter **`gaara`** (`sandMc#155` / `flyMode`, `attacker_placements` sprite disambiguation, cooldown sentinel `cd`, attacker `setTouchFloor("floor")` on `sbs`/`sbs2`, `MATCH_STATE_VERSION = 12`, `PIPELINE_VERSION = "6A-5.4"`), raising the native bundle roster from `64` to **`65 / 65` (`100%`)** playable variants (`23 / 23` playable Tier-4 / `25` audited Tier-4 forms including the 2 excluded internals, `35 / 35` Tier-3, **`19 / 19` `doWanKai`**, and **`2 / 2` internal stance swap edges**) alongside `2` stages and `2` assists:
  - Kept `minato` (`unused_fighter_swfs_count = 1`) and `sasuke_susanoo::form_susanoo` (`ExcludedInternal`) strictly out of selectable roster and `Random`, while keeping `gaara -> gaara_old` (`LegacyOldVariant`) complete.
  - Generated parity reports for `gaara` plus `4` previously ungenerated legacy fighters (`ichigo`, `ichigo_bankai`, `ichigo_vizored`, `naruto_oneTail`) so **`0` playable fighters lack parity reports** (`55 / 65` clean reports).
  - Honest SWF structure gaps preserved cleanly across **`10` fighters** flagged with `attacker_hitbox_integrity: PARTIAL` (`deidara`, `gaara` visual/mount/sensor empty attackers `sand`/`sandMc`/`cd`/`sand0`/`sbs2`/`sandBall` + `sbsHandle`/`wallHandle`, `itachi`, `kakashi_kamui`, `konan`, `orochimaru`, `pain`, `sasuke_susanoo`, `starrk`, `uryuu_ginreigojiaku`): `app_state.rs` surfaces `"Partial (empty SWF hitbox: ...)"` without fabricating missing shapes.
- **Remaining Unimplemented / Partial AS3 Combat Mechanics (`0` Unsupported, `1` Partial out of `46`)**: `addAttacker` keeps honest `Partial` status for missing original SWF `*atm` dictionary shapes and internal `ENTER_FRAME` listeners (`sbsHandle`, `wallHandle`).
- **`CharacterSelection` Scroll Layout & `moreFighter` Tray**: Displays all **`65`** converted playable variants authentically via `select.xml` inside `CharSelectScrollContainer`; interactive `moreFighter` submenu tray expansion, **`17` remaining stages**, and **`35` remaining assists** are queued for **Phase 6B** ([docs/PHASE6B_MAPS_AND_ASSISTS_PLAN.md](file:///home/giabaoqh/Projects/bvn-native/docs/PHASE6B_MAPS_AND_ASSISTS_PLAN.md)).
- **Original Flash Runtime Comparison Pending**: By [AGENTS.md](../AGENTS.md), no Flash/Ruffle runtime is embedded or launched; parity reports mark live Flash trace comparison as `PENDING`.

## 4b. Assist System (Phase 6B-2.2a, `MATCH_STATE_VERSION = 14`)

- **Native assists 24 / 37**: `kon`, `uryuu` + Batch 1 (`12`) + Batch 2a (`10`: `ichigo_hollow`, `yachiru`, `nemu`, `ikkaku`, `tsunate`, `tsuchikage`, `minato`, `kimimaro`, `sakura`, `shishio`). The other `13` remain blocked by bytecode-verified APIs (`addAttacker`, `fire`, `checkHitOwner`, `speedUp`, runtime conditionals) for `6B-2.2b` (`7`) and `6B-2.2c` (`6`). Plan: [docs/PHASE6B_2_2_PLAN.md](PHASE6B_2_2_PLAN.md) & [docs/PHASE6B_2_2B_PLAN.md](PHASE6B_2_2B_PLAN.md). They are not in `AssistRegistry` and never selectable.
- **Handshake fingerprint ignores assist gameplay data (pre-existing, found in 6B-2.1)**: `compute_config_fingerprint_with_closures` (used by the LAN/Internet `HostOffer` check and the lobby) mixes assist **ids** only, not `gameplay_fingerprint_sha256` (stage fingerprints are not mixed either). Two peers whose bundles for the same assist id differ are not refused at handshake; the divergence would surface as a GGRS desync. The sim-level `compute_match_asset_fingerprint_with_closures` does include them (tested across `24` assists in `tests/phase6b2_2a_assists.rs`). Fix needs `build_match_config` / `host_initiate_start` to receive the assist and stage registries.
- **Stored fingerprints are trusted**: bundles carry their `gameplay_fingerprint_sha256`; the runtime does not recompute it from the data (same as characters and stages).
- **Partial — native re-hit throttle**: assist per-activation hit memory (`AssistEntityState::hit_records`) is ported in `6B-2.2a` for deterministic `justHit`, while native `hit_cooldown = 6` and the `is_attacking` gate remain on `Assister`.
- **Partial — assist floor contact**: assists use `playerBottom`; original `GameLogic.isInAir` also applies `FloorVO` platforms to assists.
- **Partial — nested child-clip timing**: nested clips inside assist frames are flattened into atlas frames; their own timeline timing is a presentation approximation. Gameplay events come only from `main_mc` frame scripts.
- **Round reset of resources & buffs**: `fzqi` persists across rounds like the original (`GameState.resetFight`); `buff_attack_*`, `buff_defense_*`, and `hp_frac_fp` clear cleanly on round reset (`reset_sim_for_next_round`).
- **Edge-touching hit boxes miss**: matching `Rectangle.intersection(..).isEmpty()`, boxes that only share an edge do not hit. Example: `starrk` near HitVOs (bottom y=-21) vs low idle `bdmn` tops (y=-21, e.g. `naruto`, `ichigo`).
- **`ino` texture size**: 7 atlas pages, 49 MiB RGBA. Only selected assists are uploaded at `MatchLoading`.
- **AssistSelection layout**: grid is registry-driven (`26` slots with Random and None for `24` assists). Visual fit at 800×600 has not been checked in a real window.
- **SyncTest scenario stage**: `--synctest` now pins `xianshi`. Hashes from 6A-5.4 (`0x7e39dff817d025c9`), 6B-1 (`0xdebbfb0e6b0f8edd`), and 6B-2.1 (`0x8b593ca8eaf15e70`) changed intentionally at `V14` (`0xaac014593b761f53`) due to expanded deterministic assist/buff fields in `state_hash()`.

## 5. Pending Acceptance Items (Honest Status)

- **Manual 2-Window Interactive GUI Acceptance** on Wayland/Niri (human pointer/keyboard/clipboard walkthrough).
- **Physical LAN 2-Machine Acceptance** (Ethernet/Wi-Fi multi-host testing).
- **Real Two-Network Internet P2P Acceptance** (see [REAL_INTERNET_ACCEPTANCE.md](file:///home/giabaoqh/Projects/bvn-native/docs/REAL_INTERNET_ACCEPTANCE.md) — stays **Experimental** until verified across real external networks).
- **Windows `x86_64` MSVC Native Build & Verification** (only Linux x86_64 host is available in the current environment; CI template exists in [.github/workflows/build_cross_platform.yml](file:///home/giabaoqh/Projects/bvn-native/.github/workflows/build_cross_platform.yml) and [tools/build_windows.ps1](file:///home/giabaoqh/Projects/bvn-native/tools/build_windows.ps1)).
