# Stage Bundle Footprint, Lazy Loading & Release Soak Report (`Phase 6B-1`)

## 1. Per-Stage SWF & Native Bundle Telemetry (`19 / 19` Stages)

| Stage ID | Complexity Batch | SWF Bytes | Native Bundle Bytes | Visual Layers | Atlas Pages | Elevated Floors | X Bounds | PlayerBottom |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- | ---: |
| `desert` | `A_static_no_floors` | 197,417 | 384,298 | 2 | 1 | 0 | 0..2000 | 570.0 |
| `jianchang` | `C_dense_floors_or_wide_atlas` | 57,005 | 490,011 | 3 | 3 | 0 | 0..2047 | 554.0 |
| `jingyantin` | `C_dense_floors_or_wide_atlas` | 169,102 | 337,251 | 3 | 1 | 11 | 0..1000 | 570.0 |
| `liuhunjie` | `B_multi_floor_and_front` | 118,542 | 233,981 | 3 | 1 | 6 | 0..1000 | 570.0 |
| `louding` | `B_multi_floor_and_front` | 155,288 | 1,034,446 | 2 | 1 | 7 | 0..1000 | 578.0 |
| `mountain` | `B_multi_floor_and_front` | 1,437,421 | 837,955 | 2 | 1 | 9 | 0..2000 | 570.0 |
| `muyecun` | `B_multi_floor_and_front` | 120,695 | 1,053,259 | 2 | 1 | 9 | 0..1000 | 570.0 |
| `neixin` | `B_multi_floor_and_front` | 140,885 | 618,576 | 3 | 1 | 2 | 0..1495 | 559.0 |
| `pubu` | `C_dense_floors_or_wide_atlas` | 89,211 | 684,892 | 2 | 1 | 11 | 0..1000 | 571.0 |
| `senlin` | `C_dense_floors_or_wide_atlas` | 277,269 | 1,269,251 | 3 | 2 | 3 | 8..1607 | 556.0 |
| `shihunjietongdao` | `B_multi_floor_and_front` | 72,863 | 820,874 | 3 | 1 | 0 | 0..1000 | 570.0 |
| `shuangji` | `B_multi_floor_and_front` | 108,401 | 223,203 | 3 | 1 | 3 | 0..1000 | 572.0 |
| `snow` | `C_dense_floors_or_wide_atlas` | 809,963 | 758,810 | 2 | 1 | 11 | 0..2000 | 570.0 |
| `wenquan` | `C_dense_floors_or_wide_atlas` | 173,222 | 1,382,713 | 3 | 1 | 10 | 0..1000 | 570.0 |
| `woods` | `C_dense_floors_or_wide_atlas` | 2,007,250 | 1,027,432 | 2 | 1 | 22 | 0..2000 | 570.0 |
| `wuyingcun` | `B_multi_floor_and_front` | 65,646 | 130,417 | 3 | 1 | 7 | 0..1500 | 569.5 |
| `xianshi` | `B_multi_floor_and_front` | 118,148 | 287,757 | 3 | 1 | 2 | 0..1000 | 570.0 |
| `yuzhibocun` | `B_multi_floor_and_front` | 138,766 | 1,120,700 | 2 | 1 | 5 | 0..1000 | 570.0 |
| `zoulang` | `B_multi_floor_and_front` | 103,826 | 590,083 | 3 | 1 | 0 | 0..1307 | 554.0 |
| **Total (`19`)** | — | **6,360,920 B (6.07 MiB)** | **13,285,909 B (12.67 MiB)** | **48** | **22** | **124** | — | — |

## 2. Release `--perf-profile` & Vulkan Wayland Verification (`0.1.0-phase6b1`)

- **Standalone Release Profile (`/tmp/bvn-native-0.1.0-phase6b1`)**:
  - `catalog_discovery_ms = 2.61 ms`, `metadata_only_ms = 1.39 ms`, `stages_assists_audio_ms = 1.55 ms` (`19` stages, `2` assists, `1,616` audio cues).
  - `lazy_closure_2_chars_ms = 9.29 ms` (`4` variants) vs `eager_load_all_chars_ms = 150.21 ms` (`65` variants).
  - `canonical_3600f_ms = 169.76 ms` (`721 ns/tick`, median `0 us`, p95 `1 us`, max `13 us`), `synctest_1200f_dist2_ms = 10.96 ms`.
  - `snap_struct_bytes = 1904 B`, `snap_heap_est_bytes = 178 B`, `snap_serialized_json_bytes = 4686 B`.
  - `encrypted_p2p_3match_soak`: `desyncs = 0` (`0xf7e2df2aa21fe403` across `3` sequential rematches), `fds_start = 30 -> fds_end = 30`, `ui_ecs_headless_soak` (`320` ticks, `16` state transitions/cycle): `entities = 101 -> 371 -> 102`, `ui_med = 86 us`, `ui_p95 = 1001 us`.
- **Lazy Stage Atlas Isolation (`tests/phase6b1_stages.rs`)**:
  - `build_stage_render_registry_for_stage(..., Some(woods_idx), ...)` verified ONLY the selected stage loads GPU atlas pages (`18 / 19` unselected stage slots remain empty); `despawn_match_entities` leaves `0` `StageLayerMarker` entities on exit.
- **Wayland + RTX 3050 Vulkan GUI Boot (`/tmp/bvn-native-0.1.0-phase6b1`)**:
  - Launched `--stage woods --p1 sasuke_susanoo --p2 gaara --gui`: initialized `NVIDIA GeForce RTX 3050 Laptop GPU` (Vulkan `driver 620.85.02`) and verified `[match-loading] verified 21 required textures (LoadState::Loaded)` with zero errors in 4s clean boot.
- **Portable Bundle Footprints**: `/tmp/bvn-native-0.1.0-phase6b1` = **`870M`** (with local assets), `/tmp/bvn-native-0.1.0-phase6b1-engine` = **`160M`** (engine-only, binary `167,165,752` B).
