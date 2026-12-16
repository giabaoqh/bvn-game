//! Phase 6A-2 Pipeline Discovery, Snapshot Version v4 Compatibility & Fingerprint Tests.

use bvn_native::app_state::MenuSelectionSession;
use bvn_native::asset_root::AssetRoot;
use bvn_native::assist::AssistRegistry;
use bvn_native::character::{CharacterMetadataSummary, CharacterRegistry};
use bvn_native::config::{
    resolve_random_character_id, GameModeKind, MatchConfig, MatchConfigError, RoundRulesConfig,
};
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::handshake::{
    LanHandshakeSpec, INPUT_PROTOCOL_VERSION, LAN_PROTOCOL_VERSION,
};
use bvn_native::netcode::replay_fixture::verify_replay_fixture_from_path;
use bvn_native::simulation::{MatchSimState, MatchStateError, MATCH_STATE_VERSION};
use bvn_native::stage::StageRegistry;
use serde_json::Value;
use std::path::Path;

#[test]
fn handshake_and_snapshot_reject_incompatible_v3_and_preserve_historical_fixture() {
    assert_eq!(MATCH_STATE_VERSION, 15);

    // 1. Legacy v3..=v14 MatchSimState snapshot JSON are strictly rejected.
    let v15_json = serde_json::to_string(&MatchSimState::default()).expect("serialize v15 sim");
    for legacy_ver in [3u32, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14] {
        let mut legacy_val: Value = serde_json::from_str(&v15_json).expect("parse v15 json");
        legacy_val["version"] = Value::from(legacy_ver);
        let err = MatchSimState::from_json_checked(&legacy_val.to_string()).unwrap_err();
        assert_eq!(
            err,
            MatchStateError::VersionMismatch {
                found: legacy_ver,
                expected: 15
            }
        );
    }

    // 2. Network handshake rejects mismatched sim_version / snapshot_version (`3..=11 != 12`).
    let tuning = RollbackTuningConfig::default();
    let local = LanHandshakeSpec::new(MatchConfig::default(), &tuning, 0, 1);
    assert_eq!(local.protocol_version, LAN_PROTOCOL_VERSION);
    assert_eq!(local.input_protocol_version, INPUT_PROTOCOL_VERSION);
    let empty_chars = CharacterRegistry::from_summaries(Vec::new());
    let empty_stages = StageRegistry::default();
    let empty_assists = AssistRegistry::default();
    for legacy_ver in [3u32, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14] {
        let mut remote_legacy = local.clone();
        remote_legacy.sim_version = legacy_ver;
        remote_legacy.snapshot_version = legacy_ver;
        let hs_err = remote_legacy
            .validate_against_local(0, &empty_chars, &empty_stages, &empty_assists)
            .unwrap_err();
        assert!(
            hs_err.contains(&format!("{legacy_ver}/{legacy_ver} != local 15")),
            "unexpected: {hs_err}"
        );
    }

    // 3. Historical v3..=v14 canonical replay fixtures remain intact on disk and fail version check cleanly.
    let root = AssetRoot::resolve(Some(Path::new("."))).expect("asset root");
    for (rel, ver) in [
        ("tests/fixtures/bvn_3600f_replay_fixture.json", 3),
        ("tests/fixtures/bvn_3600f_replay_fixture_v4.json", 4),
        ("tests/fixtures/bvn_3600f_replay_fixture_v5.json", 5),
        ("tests/fixtures/bvn_3600f_replay_fixture_v6.json", 6),
        ("tests/fixtures/bvn_3600f_replay_fixture_v7.json", 7),
        ("tests/fixtures/bvn_3600f_replay_fixture_v8.json", 8),
        ("tests/fixtures/bvn_3600f_replay_fixture_v9.json", 9),
        ("tests/fixtures/bvn_3600f_replay_fixture_v10.json", 10),
        ("tests/fixtures/bvn_3600f_replay_fixture_v11.json", 11),
        ("tests/fixtures/bvn_3600f_replay_fixture_v12.json", 12),
        ("tests/fixtures/bvn_3600f_replay_fixture_v13.json", 13),
        ("tests/fixtures/bvn_3600f_replay_fixture_v14.json", 14),
    ] {
        let hist = Path::new(rel);
        if hist.is_file() {
            let err_msg = verify_replay_fixture_from_path(&root, hist).unwrap_err();
            assert!(
                err_msg.contains(&format!("sim_version {ver} != local 15")),
                "unexpected v{ver} fixture check message: {err_msg}"
            );
        }
    }
}

#[test]
fn unported_catalog_entries_never_leak_into_selection_or_random_and_missing_peer_bundle_rejected() {
    let chars_dir = Path::new("generated/characters");
    let stages_dir = Path::new("generated/stages");
    let assists_dir = Path::new("generated/assists");
    if !chars_dir.is_dir() || !stages_dir.is_dir() || !assists_dir.is_dir() {
        return;
    }

    let chars = CharacterRegistry::discover_metadata_only(chars_dir).expect("discover chars");
    let stages = StageRegistry::load_default(stages_dir).expect("stages");
    let assists = AssistRegistry::load_default(assists_dir).expect("assists");

    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&chars.summaries);

    // Ensure unlinked minato and internal susanoo form are excluded.
    let slot_ids: Vec<String> = session
        .char_slots
        .iter()
        .filter_map(|s| match s {
            bvn_native::app_state::CharGridSlot::Character { id, .. } => Some(id.clone()),
            bvn_native::app_state::CharGridSlot::Random { .. } => None,
        })
        .collect();
    for forbidden in ["minato", "sasuke_susanoo::form_susanoo"] {
        assert!(
            !slot_ids.contains(&forbidden.to_string()),
            "leaked {forbidden}"
        );
    }
    for seed in 0..32u64 {
        let picked = resolve_random_character_id(&chars.summaries, None, seed).unwrap();
        assert!(chars.summaries.iter().any(|s| s.id == picked));
    }

    // Verify peer lacking a selected fighter fails asset validation cleanly.
    if chars.summaries.iter().any(|s| s.id == "ikkaku") {
        let subset: Vec<CharacterMetadataSummary> = chars
            .summaries
            .iter()
            .filter(|s| s.id != "ikkaku")
            .cloned()
            .collect();
        let cfg = MatchConfig {
            schema_version: MATCH_STATE_VERSION,
            mode: GameModeKind::LocalMultiplayer,
            p1_character_id: "ikkaku".into(),
            p2_character_id: "ichigo".into(),
            p1_assist_id: Some("kon".into()),
            p2_assist_id: Some("uryuu".into()),
            stage_id: "shuangji".into(),
            round_rules: RoundRulesConfig::default(),
            seed: 99,
            asset_fingerprint: 0,
        };
        assert!(matches!(
            cfg.validate_against_catalog(&subset, &stages, &assists),
            Err(MatchConfigError::MissingCharacter(ref id)) if id == "ikkaku"
        ));
    }
}

#[test]
fn ikkaku_appears_in_base_roster_and_multiplayer_lobby_configs() {
    let chars_dir = Path::new("generated/characters");
    let stages_dir = Path::new("generated/stages");
    let assists_dir = Path::new("generated/assists");
    if !chars_dir.join("ikkaku/character.json").is_file() {
        return;
    }
    let chars = CharacterRegistry::discover_metadata_only(chars_dir).expect("discover chars");
    let stages = StageRegistry::load_default(stages_dir).expect("stages");
    let assists = AssistRegistry::load_default(assists_dir).expect("assists");

    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&chars.summaries);
    let (is_base, selectable) = session
        .char_slots
        .iter()
        .find_map(|s| match s {
            bvn_native::app_state::CharGridSlot::Character {
                id,
                is_base_roster,
                selectable,
                ..
            } if id == "ikkaku" => Some((*is_base_roster, *selectable)),
            _ => None,
        })
        .expect("ikkaku present in MenuSelectionSession grid");
    assert!(is_base && selectable);

    for mode in [GameModeKind::LocalMultiplayer, GameModeKind::Training] {
        let cfg = MatchConfig {
            schema_version: MATCH_STATE_VERSION,
            mode,
            p1_character_id: "ikkaku".into(),
            p2_character_id: "naruto".into(),
            p1_assist_id: Some("kon".into()),
            p2_assist_id: Some("uryuu".into()),
            stage_id: "shuangji".into(),
            round_rules: RoundRulesConfig::default(),
            seed: 42,
            asset_fingerprint: 0,
        };
        let validated = cfg
            .validate_against_catalog(&chars.summaries, &stages, &assists)
            .expect("validate ikkaku match config");
        let default_cfg = MatchConfig::default()
            .validate_against_catalog(&chars.summaries, &stages, &assists)
            .expect("validate default match config");
        assert_ne!(
            validated.expected_fingerprint, default_cfg.expected_fingerprint,
            "ikkaku matchup must produce distinct asset fingerprint"
        );
        let hs = LanHandshakeSpec::new(
            cfg,
            &RollbackTuningConfig::default(),
            validated.expected_fingerprint,
            42,
        );
        assert!(hs
            .validate_against_local(validated.expected_fingerprint, &chars, &stages, &assists)
            .is_ok());
    }
}
