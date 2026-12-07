//! Phase 6A-4.1A: Registry Load-Order / Asset-Root Determinism, Frame-0 Dispatch & UI Selection Verification.

use bvn_native::animation::{AnimationPlayerState, TypedAnimationEvent};
use bvn_native::app_state::{CharGridSlot, MenuSelectionSession};
use bvn_native::assets::{AnimationClipData, RawAnimationEvent};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{
    resolve_random_character_id, GameModeKind, MatchConfig, RosterSelectRole, RoundRulesConfig,
};
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::{
    NetInput, BTN_ATTACK, BTN_DOWN, BTN_LEFT, BTN_RIGHT, BTN_SKILL, BTN_UP,
};
use bvn_native::netcode::rollback::{
    advance_deterministic_round_state, BvnGgrsConfig, RollbackRoundState, RollbackSnapshot,
};
use bvn_native::simulation::{FighterInput, MatchSimState, StageSimConfig, MATCH_STATE_VERSION};
use bvn_native::stage::StageRegistry;
use ggrs::{GgrsRequest, SessionBuilder};
use std::fs;
use std::path::{Path, PathBuf};

fn copy_dir_recursive(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("mkdir dst");
    for entry in fs::read_dir(src).expect("read_dir src") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target);
        } else {
            fs::copy(&path, &target).expect("copy file");
        }
    }
}

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn registry_determinism_across_full_subset_reversed_extra_bundle_and_tamper_rejection() {
    let chars_dir = Path::new("generated/characters");
    let stages_dir = Path::new("generated/stages");
    let assists_dir = Path::new("generated/assists");
    if !chars_dir.join("orochimaru/character.json").is_file() {
        return;
    }

    let reg_full = CharacterRegistry::load_default(chars_dir).expect("full registry");
    let stages = StageRegistry::load_default(stages_dir).expect("stages");
    let assists = AssistRegistry::load_default(assists_dir).expect("assists");

    // 1. Minimal 2-fighter subset loaded in reversed order (`naruto` then `ichigo`)
    let mut reg_rev = CharacterRegistry::discover_metadata_only(chars_dir).expect("discover rev");
    let n_rev = reg_rev
        .ensure_loaded_closure("naruto")
        .expect("load naruto closure");
    let i_rev = reg_rev
        .ensure_loaded_closure("ichigo")
        .expect("load ichigo closure");

    // 2. Copied temp asset root with an extra unrelated bundle directory (`zzz_extra_unused_bundle`)
    let tmp_root = std::env::temp_dir().join(format!("bvn_reg_det_{}", std::process::id()));
    let _guard = TempDirGuard(tmp_root.clone());
    let _ = fs::remove_dir_all(&tmp_root);
    let tmp_chars = tmp_root.join("characters");
    fs::create_dir_all(&tmp_chars).unwrap();
    for cid in [
        "ichigo",
        "ichigo_bankai",
        "ichigo_vizored_half",
        "ichigo_vizored",
        "naruto",
        "naruto_oneTail",
        "naruto_fourTail",
    ] {
        if chars_dir.join(cid).is_dir() {
            copy_dir_recursive(&chars_dir.join(cid), &tmp_chars.join(cid));
        }
    }
    copy_dir_recursive(
        &chars_dir.join("chad"),
        &tmp_chars.join("zzz_extra_unused_bundle"),
    );
    for entry in fs::read_dir(tmp_chars.join("zzz_extra_unused_bundle")).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) == Some("json") {
            let mut val: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
            if val.get("id").is_some() {
                val["id"] = serde_json::json!("zzz_extra_unused_bundle");
            }
            if val.get("character_id").is_some() {
                val["character_id"] = serde_json::json!("zzz_extra_unused_bundle");
            }
            fs::write(&p, serde_json::to_string_pretty(&val).unwrap()).unwrap();
        }
    }
    let reg_extra = CharacterRegistry::load_default(&tmp_chars).expect("load temp extra root");

    let cfg = MatchConfig {
        schema_version: MATCH_STATE_VERSION,
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: "ichigo".into(),
        p2_character_id: "naruto".into(),
        p1_assist_id: Some("kon".into()),
        p2_assist_id: Some("uryuu".into()),
        stage_id: "shuangji".into(),
        round_rules: RoundRulesConfig::default(),
        seed: 0x6A41_0001,
        asset_fingerprint: 0,
    };

    let fp_full = cfg
        .validate_against_catalog(&reg_full.summaries, &stages, &assists)
        .unwrap()
        .expected_fingerprint;
    let fp_rev = cfg
        .validate_against_catalog(&reg_rev.summaries, &stages, &assists)
        .unwrap()
        .expected_fingerprint;
    let fp_extra = cfg
        .validate_against_catalog(&reg_extra.summaries, &stages, &assists)
        .unwrap()
        .expected_fingerprint;
    assert_eq!(fp_full, fp_rev);
    assert_eq!(fp_full, fp_extra);

    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let mut sim_full = MatchSimState::new_match_configured(
        reg_full.index_of("ichigo").unwrap(),
        reg_full.index_of("naruto").unwrap(),
        st_cfg.clone(),
        Some(0),
        Some(1),
        &reg_full.variants,
        &assists.assists,
    );
    let mut sim_rev = MatchSimState::new_match_configured(
        i_rev,
        n_rev,
        st_cfg.clone(),
        Some(0),
        Some(1),
        &reg_rev.variants,
        &assists.assists,
    );
    let mut sim_extra = MatchSimState::new_match_configured(
        reg_extra.index_of("ichigo").unwrap(),
        reg_extra.index_of("naruto").unwrap(),
        st_cfg,
        Some(0),
        Some(1),
        &reg_extra.variants,
        &assists.assists,
    );

    for t in 0..600 {
        let inp = [
            FighterInput {
                right: t < 20,
                attack_just_pressed: t == 25 || t == 90,
                skill_just_pressed: t == 45,
                down: t == 45,
                ..Default::default()
            },
            FighterInput {
                left: t < 20,
                jump_just_pressed: t == 60,
                skill_just_pressed: t == 75,
                ..Default::default()
            },
        ];
        sim_full.step_with_assists(inp, &reg_full.variants, &assists.assists);
        sim_rev.step_with_assists(inp, &reg_rev.variants, &assists.assists);
        sim_extra.step_with_assists(inp, &reg_extra.variants, &assists.assists);
        let h_full = sim_full.state_hash();
        assert_eq!(h_full, sim_rev.state_hash(), "tick {t} reversed mismatch");
        assert_eq!(
            h_full,
            sim_extra.state_hash(),
            "tick {t} extra-root mismatch"
        );
    }

    // 3. Modified character.json gameplay fingerprint / collision.json tamper mismatch rejection
    let mut ichigo_mod: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(tmp_chars.join("ichigo/character.json")).unwrap())
            .unwrap();
    ichigo_mod["gameplay_fingerprint_sha256"] = serde_json::json!("f".repeat(64));
    fs::write(
        tmp_chars.join("ichigo/character.json"),
        serde_json::to_string_pretty(&ichigo_mod).unwrap(),
    )
    .unwrap();
    // Corrupt collision.json to verify schema validation catches structural tampering too
    let col_path = tmp_chars.join("ichigo/collision.json");
    let mut col_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&col_path).unwrap()).unwrap();
    col_json["character_id"] = serde_json::json!("tampered_id");
    fs::write(&col_path, serde_json::to_string_pretty(&col_json).unwrap()).unwrap();

    let reg_tampered = CharacterRegistry::discover_metadata_only(&tmp_chars).unwrap();
    let mut cfg_with_fp = cfg.clone();
    cfg_with_fp.asset_fingerprint = fp_full;
    let err = cfg_with_fp
        .validate_against_catalog(&reg_tampered.summaries, &stages, &assists)
        .unwrap_err();
    assert!(
        err.to_string().contains("fingerprint mismatch"),
        "expected fingerprint mismatch rejection, got {err}"
    );
    let err_tamper = CharacterRegistry::load_default(&tmp_chars).unwrap_err();
    assert!(
        err_tamper.to_string().contains("character_id mismatch"),
        "expected tampered collision.json rejection, got {err_tamper}"
    );
}

#[test]
fn ui_selection_exposes_deidara_old_and_orochimaru_partial_compatibility_without_parent() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("orochimaru/character.json").is_file() {
        return;
    }
    let reg = CharacterRegistry::discover_metadata_only(chars_dir).expect("discover chars");
    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&reg.summaries);

    let mut deidara_found = None;
    let mut orochimaru_found = None;
    for (idx, slot) in session.char_slots.iter().enumerate() {
        if let CharGridSlot::Character {
            id,
            is_base_roster,
            select_role,
            submenu_parent,
            compat_label,
            selectable,
            ..
        } = slot
        {
            if id == "deidara_old" {
                deidara_found = Some((
                    idx,
                    *is_base_roster,
                    *select_role,
                    submenu_parent.clone(),
                    *selectable,
                ));
            } else if id == "orochimaru" {
                orochimaru_found = Some((idx, compat_label.clone(), *selectable));
            }
        }
    }

    // `deidara_old` is directly navigable/confirmable in UI even without `deidara` parent converted,
    // while excluded from `resolve_random_character_id` when it shouldn't sit on base random grid.
    let (d_idx, d_base, d_role, d_parent, d_sel) =
        deidara_found.expect("deidara_old must be in char_slots");
    assert!(!d_base);
    assert_eq!(d_role, RosterSelectRole::LegacyOldVariant);
    assert_eq!(d_parent.as_deref(), Some("deidara"));
    assert!(d_sel);
    assert_eq!(
        session.resolve_char_slot(d_idx, &reg.summaries).as_deref(),
        Some("deidara_old")
    );
    for seed in 0..48u64 {
        let picked = resolve_random_character_id(&reg.summaries, Some(1), seed).unwrap();
        assert_ne!(picked, "deidara_old");
    }

    // `orochimaru` surfaces empty SWF hitbox integrity disclosure cleanly while remaining selectable
    let (o_idx, o_compat, o_sel) = orochimaru_found.expect("orochimaru must be in char_slots");
    assert!(o_sel);
    assert!(
        o_compat.contains("Partial") && o_compat.contains("zzz1") && o_compat.contains("snake"),
        "expected Orochimaru Partial empty SWF hitbox label, got {o_compat}"
    );
    assert_eq!(
        session.resolve_char_slot(o_idx, &reg.summaries).as_deref(),
        Some("orochimaru")
    );
}

#[test]
fn start_frame_zero_events_fire_once_no_loop_double_fire_no_end_to_idle_leak_and_rollback() {
    let clips = vec![
        AnimationClipData {
            label: "站立".into(),
            start_frame: 1,
            end_frame: 2,
            frame_count: 2,
            fps: 30,
            duration_ticks_60hz: 4,
            loop_behavior: "loop".into(),
            loop_target: Some("站立".into()),
            frames: vec![1, 2],
            events: vec![RawAnimationEvent {
                frame: 1,
                controller: "mc_ctrler".into(),
                method: "idle".into(),
                args: vec![],
                condition: None,
            }],
            follow_anchors: Default::default(),
        },
        AnimationClipData {
            label: "test_loop".into(),
            start_frame: 10,
            end_frame: 11,
            frame_count: 2,
            fps: 30,
            duration_ticks_60hz: 4,
            loop_behavior: "loop".into(),
            loop_target: Some("test_loop".into()),
            frames: vec![10, 11],
            events: vec![RawAnimationEvent {
                frame: 10,
                controller: "mc_ctrler".into(),
                method: "addQi".into(),
                args: vec!["5".into()],
                condition: None,
            }],
            follow_anchors: Default::default(),
        },
        AnimationClipData {
            label: "test_end".into(),
            start_frame: 20,
            end_frame: 21,
            frame_count: 2,
            fps: 30,
            duration_ticks_60hz: 4,
            loop_behavior: "end_to_idle".into(),
            loop_target: None,
            frames: vec![20, 21],
            events: vec![RawAnimationEvent {
                frame: 20,
                controller: "mc_ctrler".into(),
                method: "dash".into(),
                args: vec!["5".into()],
                condition: None,
            }],
            follow_anchors: Default::default(),
        },
    ];

    // 1. Loop clip: frame 10 (cursor 0) must fire ONCE per cycle, never twice on wrap!
    let mut p = AnimationPlayerState::default();
    p.go_frame(1, true, true);
    let mut qi_ticks = Vec::new();
    for t in 0..8 {
        let out = p.step_60hz_tick(&clips);
        for ev in out.triggered_events {
            if matches!(ev, TypedAnimationEvent::AddQi(_)) {
                qi_ticks.push(t);
            }
        }
    }
    assert_eq!(
        qi_ticks,
        vec![0, 4],
        "loop frame-0 event must fire strictly once per 4-tick cycle"
    );

    // 2. end_to_idle: must NOT leak idle frame-0 event while playing == false!
    let mut p2 = AnimationPlayerState::default();
    p2.go_frame(2, true, true);
    let mut leaked_idle = false;
    let mut saw_dash = 0;
    for _ in 0..6 {
        let out = p2.step_60hz_tick(&clips);
        for ev in out.triggered_events {
            match ev {
                TypedAnimationEvent::Dash { .. } => saw_dash += 1,
                TypedAnimationEvent::Idle => leaked_idle = true,
                _ => {}
            }
        }
    }
    assert_eq!(saw_dash, 1);
    assert!(
        !leaked_idle,
        "end_to_idle must not spuriously fire idle start_frame events"
    );

    // 3. cadence == 1 preserves start_frame events when advancing to frame 1 in one tick
    let mut p3 = AnimationPlayerState::default();
    p3.go_frame(2, true, true);
    let out_fast = p3.step_60hz_tick_with_cadence(&clips, 1);
    assert!(
        out_fast
            .triggered_events
            .iter()
            .any(|e| matches!(e, TypedAnimationEvent::Dash { .. })),
        "cadence==1 step must preserve start_frame event"
    );

    // 4. Snapshot save/restore + GGRS SyncTest on ichigo_vizored (`招12` frame-0 dispatch)
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("ichigo_vizored/character.json").is_file() {
        return;
    }
    let chars = CharacterRegistry::load_default(chars_dir).unwrap();
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let v_idx = chars.index_of("ichigo_vizored").unwrap();
    let n_idx = chars.index_of("naruto").unwrap();
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);

    for dist in [2usize, 4, 7] {
        let mut session = SessionBuilder::<BvnGgrsConfig>::new()
            .with_num_players(2)
            .unwrap()
            .with_input_delay(2)
            .with_max_prediction_window(8)
            .with_check_distance(dist)
            .start_synctest_session()
            .unwrap();
        let sim = MatchSimState::new_match_configured(
            v_idx,
            n_idx,
            st_cfg.clone(),
            Some(0),
            Some(1),
            &chars.variants,
            &assists.assists,
        );
        let rs = RollbackRoundState {
            round_number: 1,
            wins_to_win: 2,
            round_time_secs: 60,
            hp_scale_pct: 100,
            ..Default::default()
        };
        let mut snap = RollbackSnapshot::new(sim, rs);
        for f in 0..300 {
            let mut b0 = 0u16;
            if f == 20 {
                b0 |= BTN_DOWN | BTN_SKILL;
            } else if f == 45 {
                b0 |= BTN_ATTACK;
            } else if f % 40 < 10 {
                b0 |= BTN_RIGHT;
            }
            let b1 = if f % 35 == 10 { BTN_LEFT | BTN_UP } else { 0 };
            session.add_local_input(0, NetInput::from_bits(b0)).unwrap();
            session.add_local_input(1, NetInput::from_bits(b1)).unwrap();
            for req in session.advance_frame().unwrap() {
                match req {
                    GgrsRequest::SaveGameState { cell, frame } => {
                        let cs = compute_rollback_checksum(&snap);
                        cell.save(frame, Some(snap.clone()), Some(cs));
                    }
                    GgrsRequest::LoadGameState { cell, .. } => {
                        snap = cell.load().expect("snap");
                    }
                    GgrsRequest::AdvanceFrame { inputs } => {
                        let i0 = inputs[0]
                            .0
                            .to_fighter_input(NetInput::from_bits(snap.prev_buttons[0]));
                        let i1 = inputs[1]
                            .0
                            .to_fighter_input(NetInput::from_bits(snap.prev_buttons[1]));
                        snap.prev_buttons = [inputs[0].0.buttons, inputs[1].0.buttons];
                        snap.sim
                            .step_with_assists([i0, i1], &chars.variants, &assists.assists);
                        advance_deterministic_round_state(&mut snap);
                    }
                }
            }
        }
    }
}
