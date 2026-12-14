# Assist Performance Report (Phase 6B-2.1)

Release binary, Arch Linux (Wayland session, headless runs). Rendered FPS is **not** measured here (Pending).

## `--perf-profile`
| Metric | 6A-5.4 | 6B-2.1 |
|---|---|---|
| assists in registry | 2 | 14 |
| `stages_assists_audio_ms` | – | 4.61 |
| `asset_load_ms` | – | 180.68 |
| `eager_load_all_chars_ms` | 163.05 | 160.6 |
| `sim_3600f_ns_avg` | 976 | 744 |
| `sim_3600f_p95_us` / max | – | 1 / 12 |
| `synctest_1200f_dist2_ms` | – | 11.57 |
| `snap_struct_bytes` / heap / JSON | 1904 / 153 / 4590 | 1904 / 178 / 4687 |
| Noise_XX 3-match soak (Invite → Rematch → ReturnToRoom) | 0 desyncs | 0 desyncs, hash `0x9c31493c5fd0e412` ×3 |
| RSS start / peak (headless) | – | 36 MiB / 303 MiB |
| fds start / end | 30 / 30 | 4 / 4 |

Release `--synctest 2,4,6,8`: average step 1 µs, peak resimulation 29–74 µs.

## Matrices
`assist_matrix` (2086 cells, 360 frames, dual-run + snapshot restore each, 6 threads) finished in well under the 2m27s that the release build itself took.

## Texture memory
Promoted assist atlases total **82.3 MiB RGBA** (ino alone 49 MiB, 7 pages). Before this phase `MatchLoading` uploaded every assist atlas. It now uploads only the selected assists (`build_assist_render_registry_with_root(.., Some(selected))`), matching the lazy stage loading from 6B-1. Worst case per match: ino + uryuu ≈ 55 MiB. Tested by `tests/phase6b2_1_assists.rs::match_loading_uploads_only_selected_assist_atlases`.

## Pending
Rendered FPS and GPU VRAM on real hardware; Windows build.
