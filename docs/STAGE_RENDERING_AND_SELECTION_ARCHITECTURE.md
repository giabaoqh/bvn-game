# Stage Rendering, Lazy Loading & Stage Selection Architecture (`Phase 6B-1`)

## 1. Stage Registry & Deterministic Ordering

- [src/stage/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/stage/mod.rs) loads native bundles under `generated/stages/`, ignores hidden `.staging`/`.backup_*` directories, and sorts playable stages in canonical `manifest.json` (`map.xml`) order rather than alphabetical filesystem order.
- `StageDef` carries `gameplay_fingerprint_sha256` and optional `thumbnail`.
- `StageRegistry::resolve_random_stage_id(seed)` uses SplitMix64 to pick a concrete playable stage ID deterministically (`"random"` never enters simulation).

## 2. Lazy Per-Stage GPU Atlas Loading & Layer Rendering

- **Lazy Stage Atlas Upload**: [src/rendering/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/rendering/mod.rs) adds `build_stage_render_registry_for_stage(registry, selected_stage_idx, ...)`, wired from `MatchLoading` in [src/app_state.rs](file:///home/giabaoqh/Projects/bvn-native/src/app_state.rs) with `Some(stage_idx)`. Unused stage atlas PNGs (`18/19` maps) keep empty `StageAtlasBundle` entries and do not allocate GPU textures or menu memory.
- **Hidden Collision Layer Filtering**: `sync_stage_layers_and_camera` skips any `"floor"` debug collision layer (`MapMain.as:173-176` uses `bg`, `map`, `front`, `front_fix` visually).
- **Parallax & Optical Foreground Fade**:
  - Pinned `bg` layers keep centered at `800×600` viewports and interpolate smoothly across `1500px` wide `bg` panoramas (`mountain`, `woods`) using horizontal camera pan fraction.
  - `front` layers (`z_order = 10`) apply horizontal parallax `(cam_x - stage_center_x) * 0.1` (`MapMain.render`), and both `front` and `front_fix` fade to `alpha = 0.5` when intersecting fighter bounds (`MapLayer.renderOptical`).
  - `despawn_match_entities` cleans up all `StageLayerMarker` entities on match exit / return to menu.

## 3. Paginated Stage Selection UI & Lobby Random Stage Sync

- **Local / Training Selection**: [src/app_state.rs](file:///home/giabaoqh/Projects/bvn-native/src/app_state.rs) (`StageGridSlot`, `MenuSelectionSession::build_stage_slots`, `resolve_stage_slot`) and [src/ui/menus.rs](file:///home/giabaoqh/Projects/bvn-native/src/ui/menus.rs) (`setup_stage_selection`, `update_stage_selection`) display a paginated `4×2` (`8` cards/page) grid covering `Random Stage` + all `19` playable arenas from `800×600` to `2560×1440`, supporting `WASD`/Arrow keys, `Q`/`E`/`PageUp`/`PageDown` pagination, mouse hover/click, thumbnail loading, sanitized Romanized/English stage names ([src/ui/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/ui/mod.rs)), and live arena geometry/BGM summary.
- **LAN & Internet Lobby Sync**: [src/netcode/lobby.rs](file:///home/giabaoqh/Projects/bvn-native/src/netcode/lobby.rs) and [src/ui/multiplayer.rs](file:///home/giabaoqh/Projects/bvn-native/src/ui/multiplayer.rs) let Host cycle through all `19` playable stages plus `Random Stage` (`stage_is_random`), invalidate both peers' `ready` state on any change, resolve `stage_id` deterministically on `host_initiate_start_with_stages` and on mutual `Rematch`, and validate the resolved concrete stage on Guest before `MatchConfigAccept`.
