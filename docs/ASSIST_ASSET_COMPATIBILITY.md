# Assist Asset Compatibility

| Assist | Frames | Atlas pages | Atlas bytes | Sound cues | Note |
|---|---|---|---|---|---|
| kon | 102 | 1 | 12748 | 2 | pre-existing, rebuilt bit-identical |
| uryuu | 63 | 1 | 317107 | 3 | pre-existing, rebuilt bit-identical |
| gin | 70 | 1 | 119670 | 2 | |
| grimmjow | 118 | 1 | 85614 | 5 | |
| halibel | 71 | 1 | 87427 | 2 | |
| hinata | 66 | 1 | 135163 | 2 | |
| hiruko | 81 | 1 | 83384 | 2 | |
| ichigo_padipata | 68 | 1 | 364635 | 1 | |
| ino | 73 | 7 | 641177 | 2 | full-screen zoom frames up to 1521×1286, no downscale |
| jiraiya | 86 | 1 | 374644 | 1 | |
| kenpachi | 104 | 1 | 291146 | 3 | no explicit `finish`; implicit end only |
| obito_trueColors | 76 | 1 | 126731 | 3 | FFDec cannot decompile; read from bytecode |
| starrk | 100 | 1 | 769506 | 7 | uses `slowDown` |
| suigetsu | 76 | 1 | 90941 | 2 | FFDec cannot decompile; uses `slowDown` |

## Rules
- Assets come from the user's local `original/bvn-3.5.zip` via `imported/`; nothing is downloaded or uploaded.
- `generated/`, `exported/`, `imported/` stay out of Git.
- Engine-only packages ship no assist art; local-assets packages copy the promoted bundles from the user's machine.
- `validate_native_assets.py`: 100/100 bundles OK. `--check-completeness` still reports 23 missing assists (blocked, expected) and 10 pre-existing `attacker_hitbox_integrity` partials.

## Partial
- `ino` uses 7 atlas pages (VRAM cost higher than other assists).
- Nested child clips inside atlas frames are flattened at export; their own timing is a presentation approximation.
