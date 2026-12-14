# Assist Conversion Pipeline (`6B-2.1`)

## Entry points
```
.venv/bin/python -I tools/extract_assists.py --catalog-out generated/catalog/assist_catalog.json --dry-run
.venv/bin/python -I tools/extract_assists.py --assists gin starrk
.venv/bin/python -I tools/build_pipeline.py            # incremental, all promoted assists
.venv/bin/python -I tools/generate_assist_plan.py      # dependency plan + recommended batches
.venv/bin/python -I tools/generate_assist_reports.py   # parity reports + port docs + catalog doc
```
`--force` on `build_pipeline.py` ignores the digest cache. `--dry-run` reports dirty/skipped without writing.

## Stages
1. **Catalog**: `parse_assist_xml` reads `assist.xml` in selection order. `is_random_selector` drops `random*`. Source SWF → `main_mc` sprite via `SymbolClass`.
2. **Analyze**: `assist_abc.analyze_main_class` decodes `defineAction` HitVOs and `addFrameScript` frame methods. Obfuscator decoy branches are constant-folded with JS semantics; runtime-dependent branches become `unsupported_conditional`. Bounded: `MAX_STEPS=50000`, `MAX_STACK=256`, no arbitrary AS3 is executed.
3. **Classify**: each call is gameplay, presentation or ignored. Anything else is a blocker. Blocked assists are never written to `generated/assists`.
4. **Export**: FFDec `-selectid <sid> -export sprite` and `-export sound` into `exported/assist/<id>/` (local only).
5. **Build**: atlas pages + `assist.json` + `conversion_report.json` into `generated/assists/.staging_<id>/`.
6. **Validate**: `validate_assist_dir` (frames, atlas references, hitboxes vs HitVOs, schema).
7. **Promote**: atomic rename over the old bundle. On failure the staging dir is removed and the old bundle is untouched (tested in `tools/test_phase6b2_1.py`).
8. **Manifest**: `generated/assists/manifest.json`, `generated/audio/manifest.json` (assists section).

## Reproducibility
- Two independent full builds of 14 assists: 63 files, SHA-256 identical to each other and to production.
- `kon` and `uryuu` rebuilt by the new pipeline are bit-identical to the pre-6B-2.1 bundles.
- Incremental: a matching digest cache skips 14/14; an empty cache marks all dirty.

## Fingerprint
`gameplay_fingerprint_sha256` covers skills, timeline events and hitboxes (not art). The match fingerprint uses it, so peers with different assist gameplay data refuse to connect.
