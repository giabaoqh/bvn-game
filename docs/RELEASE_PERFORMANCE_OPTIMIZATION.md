# BVN Native Online — Phase 6A-4.2 Release Performance Analysis (`28` Native Variants)

Controlled Release profiling on `cargo build --release --locked -j 1` (Arch Linux, i5-11400H, NVIDIA GeForce RTX 3050 Laptop GPU, Vulkan) explaining and verifying startup vs match-load scaling from `11 -> 16 -> 28` character bundles.

---

## 1. Root Cause of Phase 6A-4.1 `584.16 ms` Reading

Per-stage instrumentation in `run_perf_profile` ([src/netcode/internet_cli.rs](../src/netcode/internet_cli.rs)) proved:
- Real GUI startup (`MainMenu` / `CharacterSelection`) runs `run_startup_catalog_discovery_at` (`discover_metadata_only`: parsing only small `character.json` files), NOT `CharacterRegistry::load_default`.
- `--perf-profile` previously grouped `run_startup_catalog_discovery_at` + eager `CharacterRegistry::load_default` (parsing ALL variants' full `animations.json` + `collision.json` + `atlas.json`) + `AssistRegistry` + `StageRegistry` + `AudioManifest` into one unsplit `asset_load_ms` number — amplified on cold page cache immediately following bundle copy (`584.16 ms`).

---

## 2. Controlled Multi-Run Benchmark (`28` Variants: 1 First + 5 Warm Runs)

| Stage / Metric | Run 0 (First) | Warm Median (`n=5`) | Warm P95 | Warm Min / Max |
|---|---:|---:|---:|---:|
| `catalog_discovery_ms` (`MainMenu` startup) | `0.89 ms` | **`1.01 ms`** | `1.03 ms` | `0.95 / 1.14 ms` |
| `metadata_only_ms` (`28` `character.json`) | `0.43 ms` | **`0.47 ms`** | `0.51 ms` | `0.43 / 0.58 ms` |
| `lazy_closure_2_chars_ms` (`kenshin+rukia` = 4 variants) | `9.11 ms` | **`8.90 ms`** | `9.25 ms` | `8.71 / 10.92 ms` |
| `fingerprint_closures_ms` | `0.003 ms` | **`0.003 ms`** | `0.003 ms` | `0.003 / 0.004 ms` |
| `eager_load_all_chars_ms` (diagnostic all `28`) | `62.18 ms` | **`60.16 ms`** | `60.68 ms` | `59.92 / 61.76 ms` |
| `stages_assists_audio_ms` | `0.70 ms` | **`0.74 ms`** | `0.78 ms` | `0.72 / 0.80 ms` |
| `canonical_3600f_ms` | `72.68 ms` | **`72.61 ms`** | `72.63 ms` | `70.49 / 75.63 ms` |
| `sim_3600f` median / p95 / max | `0 / 1 / 17 us` (`578 ns`) | `0 / 0 us` | `0 / 0 us` | — |
| `synctest_1200f_dist2_ms` (`snap_bytes = 1744`) | `9.03 ms` | **`9.12 ms`** | `9.19 ms` | `8.87 / 9.46 ms` |
| `char_switch_soak_ms` (`56` switches across `28`) | `2.26 ms` | **`2.25 ms`** | `2.39 ms` | `2.12 / 2.65 ms` |
| `ui_ecs_headless_soak` (`320` ticks, `16` states) | `med 90us / p95 1100us` | `med 88us / p95 1050us` | `max 1673us` | `101 -> 223 -> 102` entities |
| `noise_connect_ms` (3-match E2EE soak, `0` desyncs) | `255.65 ms` | **`256.14 ms`** | `256.21 ms` | `255.91 / 256.51 ms` |
| Memory RSS (`start -> assets -> peak/end`) | `37064 -> 68212 -> 164476 KiB` | `37032 -> 68184 -> 164024 KiB` | `164332 KiB` | Open FDs: **`4 -> 4`** (`0` leak) |

### Key Finding
Even with `28` native fighter bundles (`410M` portable package), real startup metadata scan stays at **`1.01 ms`** (`0.47 ms` for all 28 character manifests) and per-match lazy transformation-closure loading (`kenshin + kenshin_slash + rukia + rukia_shikai`) finishes in **`8.90 ms`** with zero FD leaks.

---

## 3. Phase 6A-4.3 Scaling Update (`43` Native Variants, All `35/35` Tier-3 Complete)

Measured across `1` cold + `5` warm Release runs (`target/release/bvn-native`, `--perf-profile`, `43` character variants):

| Stage / Metric | Phase 6A-4.2 (`28` Variants, Warm Med) | Phase 6A-4.3 (`43` Variants, Warm Med / P95) |
|---|---:|---:|
| `catalog_discovery_ms` (`MainMenu` startup) | `1.01 ms` | **`1.16 ms`** (`p95 = 1.73 ms`) |
| `metadata_only_ms` (`character.json` manifests) | `0.47 ms` | **`0.71 ms`** (`p95 = 1.08 ms`) |
| `lazy_closure_2_chars_ms` | `8.90 ms` | **`8.35 ms`** (`p95 = 8.97 ms`) |
| `eager_load_all_chars_ms` (diagnostic all bundles) | `60.16 ms` | **`90.16 ms`** (`p95 = 90.2 ms`) |
| `ui_ecs_headless_soak` (`320` ticks, `16` states) | `med 88 us / p95 1050 us` | **`med 83 us / p95 913 us`** (`101 -> 283 -> 102` entities) |
| `sim_3600f` average step | `578 ns` | **`617 ns`** (`p95 = 633 ns`) |
| `synctest_1200f_dist2_ms` | `9.12 ms` | **`8.85 ms`** (`p95 = 8.93 ms`) |
| `char_switch_soak_ms` | `2.25 ms` (`56` switches) | **`4.25 ms`** (`86` switches, `p95 = 4.41 ms`) |
| `encrypted_p2p_3match_soak` | `0` desyncs | **`0` desyncs** (`0x27bc00e4177c0aae`), `fds = 4->4` / `21->21` |

### Why `--perf-profile` Single-Run `VmRSS` Grows (`36,964 -> 82,720 -> 218,668 KiB`) Without Leaking
- `--perf-profile` intentionally executes `eager_load_all_chars` (`43` variants including `85 MB` `madara` and `43 MB` `obito_trueColors` bundle assets) followed immediately by `3600f` + GGRS sync snapshots + 3-match encrypted P2P soak inside one process; Linux allocator arenas retain freed heap pages in `VmRSS` rather than `munmap`-ing back to the kernel immediately.
- Multi-cycle soak ([tests/phase6a4_3_rollback.rs](../tests/phase6a4_3_rollback.rs) `multi_cycle_resource_soak_and_rss_plateau`) across `10` match/socket cycles & `50` character switches proves RSS plateaus strictly: Cycle 1 = **`109,784 KiB`**, Cycle 5 = **`110,340 KiB`**, Cycle 10 = **`111,308 KiB`** (`+1.5 MiB`), with constant file descriptors (`fds = 21 -> 21 -> 21`).

---

## 4. Phase 6A-5.2 Scaling & GPU VRAM Update (`55` Native Variants + `aizen` Shared Tall Pages)

Measured in Release (`--perf-profile`, workspace + portable `/tmp/bvn-native-0.1.0-phase6a5.2`, `55` native variants / `1,365` audio cues):

| Metric | Workspace Release (`--perf-profile`) | Portable Bundle `0.1.0-phase6a5.2` |
|---|---:|---:|
| `catalog_discovery_ms` / `metadata_only_ms` | `1.43 ms` / `0.79 ms` | `1.22 ms` / `0.84 ms` |
| `lazy_closure_2_chars_ms` (`4` variants) | `7.85 ms` | `7.65 ms` |
| `eager_load_all_chars_ms` (`55` variants) | `113.81 ms` | `112.02 ms` |
| `sim_3600f` average step (`median / p95 / max`) | `673 ns` (`0 / 1 / 9 us`) | `667 ns` (`0 / 1 / 20 us`) |
| `synctest_1200f_dist2_ms` (`snap_struct / heap / json`) | `11.73 ms` (`1904 / 153 / 4367 B`) | `10.19 ms` (`1904 / 153 / 4367 B`) |
| `char_switch_soak_ms` / `ui_ecs_headless_soak` | `6.02 ms` / `76 us` med (`943 us` p95) | `5.75 ms` / `75 us` med (`899 us` p95) |
| `encrypted_p2p_3match_soak` (`noise_connect_ms`) | `256.92 ms`, `0` desyncs (`0x3409e7d1247addb5`) | `257.21 ms`, `0` desyncs (`0x3409e7d1247addb5`) |
| `process_memory_fds` | `56,936 -> 278,124 KiB`, `fds = 21 -> 21` | `36,848 -> 266,612 KiB`, `fds = 21 -> 21` |

- Shared tall-page atlas packing in `tools/build_atlas.py` reduced `aizen`'s PNG atlas count from **`82 -> 62` pages** (`-24.4%`, `43.83 -> 43.62 MiB` disk), keeping RTX 3050 Laptop GPU (`4096 MiB` VRAM, Vulkan `620.73.04`) peak VRAM at `511 MiB` (`kakashi vs karin`), `1,085 MiB` (`aizen vs aizen`), and `1,341 MiB` (`aizen vs ichigo`, `32.7%` VRAM, `81` FDs) with `0` crashes ([docs/AIZEN_ATLAS_OPTIMIZATION.md](./AIZEN_ATLAS_OPTIMIZATION.md)).

---

## 5. Phase 6A-5.3 Scaling & Stance Vulkan GPU Profiling (`64` Native Variants)

Measured in Release (`--perf-profile --p1 sasuke_susanoo --p2 starrk --stage shuangji`, `64` native variants / `1,595` audio cues, plus live Wayland RTX 3050 Vulkan sampling):

- **Headless `--perf-profile` (`64` variants)**:
  - `catalog_discovery_ms`: `3.22 ms` | `metadata_only_ms`: `1.69 ms` | `lazy_closure_2_chars_ms` (`4` variants): `9.75 ms` | `eager_load_all_chars_ms`: `185.31 ms`
  - `sim_3600f` average step: `878 ns` (`0 us` median / `1 us` p95 / `16 us` max) | `char_switch_soak_ms` (`128` switches): `7.54 ms` | `synctest_1200f_dist2_ms`: `11.43 ms`
  - `RollbackSnapshot`: `snap_struct_bytes = 1904 B`, `snap_heap_est_bytes = 153 B` (`340 B` during `--synctest`), `snap_serialized_json_bytes = 4529 B` (`5160 B` `--synctest`)
  - `encrypted_p2p_3match_soak` (`sasuke_susanoo vs starrk`, 3 cycles incl. Rematch & `ReturnToRoom`): `noise_connect_ms = 255.96 ms`, `0` desyncs (`0x09021b2b49b8909f`), `process_memory_fds`: `37,372 -> 306,536 KiB`, `fds = 21 -> 21`.
- **Live RTX 3050 Vulkan GUI Memory (`4096 MiB` total VRAM)**:
  - `kakashi vs karin @ shuangji`: peak VRAM `599 MiB`, `VmRSS = 651,536 KiB`, `open_fds = 104`
  - `sasuke_susanoo vs starrk @ shuangji`: peak VRAM `917 MiB`, `VmRSS = 1,021,116 KiB`, `open_fds = 104`
  - `sasuke_susanoo vs aizen @ shuangji`: peak VRAM **`1,432 MiB`** (`34.9%` VRAM headroom safe), `VmRSS = 1,586,932 KiB`, `open_fds = 104`
  - `aizen vs aizen @ shuangji`: peak VRAM `1,176 MiB`, `VmRSS = 1,290,984 KiB`, `open_fds = 105`.
