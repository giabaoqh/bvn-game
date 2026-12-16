//! Phase 6A-3G Pipeline Validation, Snapshot Version (`v3/v4 != v5`),
//! Fingerprint Security, and Parity Report Contract Tests.

use bvn_native::asset_root::AssetRoot;
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{GameModeKind, MatchConfig, MatchConfigError, RoundRulesConfig};
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::discovery::LanDiscoveryPacket;
use bvn_native::netcode::handshake::{LanHandshakeSpec, BUILD_COMPAT_ID, INPUT_PROTOCOL_VERSION};
use bvn_native::netcode::internet_peer::{
    InternetRole, PeerConnectionDescriptor, PeerIdentityKeypair,
};
use bvn_native::netcode::internet_transport::build_noise_prologue;
use bvn_native::netcode::lobby::{LobbyEnvelope, LobbyMessage, LOBBY_PROTOCOL_VERSION};
use bvn_native::netcode::replay_fixture::verify_replay_fixture_from_path;
use bvn_native::simulation::{
    FighterInput, MatchSimState, MatchStateError, StageSimConfig, MATCH_STATE_VERSION,
};
use bvn_native::stage::StageRegistry;
use serde_json::Value;
use std::path::Path;

#[test]
fn version_mismatch_v3_and_v4_rejected_across_sim_config_and_all_network_layers() {
    assert_eq!(MATCH_STATE_VERSION, 15);

    let root = AssetRoot::resolve(Some(Path::new("."))).expect("workspace asset root");
    let chars = CharacterRegistry::discover_metadata_only(&root.generated_characters())
        .expect("discover chars");
    let stages = StageRegistry::load_default(&root.generated_stages()).expect("stages");
    let assists = AssistRegistry::load_default(&root.generated_assists()).expect("assists");
    let tuning = RollbackTuningConfig::default();

    let v8_sim_json = serde_json::to_string(&MatchSimState::default()).expect("sim json");
    let v8_cfg_json = MatchConfig::default().to_json_string().expect("cfg json");
    let local_hs = LanHandshakeSpec::new(MatchConfig::default(), &tuning, 0, 1);
    let keys = PeerIdentityKeypair::generate().unwrap();
    let base_desc = PeerConnectionDescriptor::build(
        101,
        InternetRole::Host,
        "127.0.0.1:7200".parse().unwrap(),
        keys.public_identity(),
        Some(60),
        Vec::new(),
    )
    .expect("build v1 descriptor");
    let base_disc = LanDiscoveryPacket::new(
        1,
        "Room".into(),
        7000,
        None,
        1,
        true,
        tuning.input_delay,
        tuning.max_prediction_window,
    );
    let base_env = LobbyEnvelope {
        lobby_protocol_version: LOBBY_PROTOCOL_VERSION,
        build_compat: BUILD_COMPAT_ID.to_string(),
        sim_version: MATCH_STATE_VERSION,
        input_protocol_version: INPUT_PROTOCOL_VERSION,
        room_id: 1,
        seq: 1,
        ack_seq: 0,
        revision: 1,
        message: LobbyMessage::ReadyState {
            ready: true,
            for_revision: 1,
        },
    };

    for legacy in [3u32, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13] {
        // 1. MatchSimState snapshot
        let mut s_val: Value = serde_json::from_str(&v8_sim_json).unwrap();
        s_val["version"] = Value::from(legacy);
        assert_eq!(
            MatchSimState::from_json_checked(&s_val.to_string()).unwrap_err(),
            MatchStateError::VersionMismatch {
                found: legacy,
                expected: 15
            }
        );

        // 2. MatchConfig
        let mut c_val: Value = serde_json::from_str(&v8_cfg_json).unwrap();
        c_val["schema_version"] = Value::from(legacy);
        assert!(matches!(
            MatchConfig::from_json_checked(&c_val.to_string()),
            Err(MatchConfigError::InvalidRules(msg)) if msg.contains(&legacy.to_string())
        ));

        // 3. LAN Handshake
        let mut hs = local_hs.clone();
        hs.sim_version = legacy;
        hs.snapshot_version = legacy;
        assert!(hs
            .validate_against_local(0, &chars, &stages, &assists)
            .unwrap_err()
            .contains(&format!("{legacy}/{legacy} != local 15")));

        // 4. Internet PeerConnectionDescriptor & Invite/ICE codes
        let mut desc = base_desc.clone();
        desc.sim_version = legacy;
        assert!(desc
            .validate_for_connect(Some(InternetRole::Host), desc.created_unix_s + 1)
            .unwrap_err()
            .contains(&format!("sim_version {legacy}")));

        // 5. LAN Discovery Beacon Packet
        let mut disc = base_disc.clone();
        disc.sim_version = legacy;
        assert!(disc
            .validate_compat()
            .unwrap_err()
            .contains(&format!("{legacy} != 15")));

        // 6. Lobby Envelope
        let mut env = base_env.clone();
        env.sim_version = legacy;
        assert!(env
            .validate_compatibility()
            .unwrap_err()
            .contains(&format!("{legacy} != local 15")));
    }

    // 7. Noise_XX cryptographic handshake prologue embeds MATCH_STATE_VERSION (preventing downgrade)
    let p_a = build_noise_prologue(777);
    assert!(p_a
        .windows(4)
        .any(|w| w == MATCH_STATE_VERSION.to_le_bytes()));
    assert!(!p_a.windows(4).any(|w| w == 13u32.to_le_bytes()));

    // 8. Canonical replay fixtures: v3..=v14 rejected untouched; v15 verified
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
        let path = Path::new(rel);
        if path.is_file() {
            let err = verify_replay_fixture_from_path(&root, path).unwrap_err();
            assert!(
                err.contains(&format!("sim_version {ver} != local 15")),
                "{err}"
            );
        }
    }
    let v15_path = Path::new("tests/fixtures/bvn_3600f_replay_fixture_v15.json");
    assert!(v15_path.is_file(), "v15 canonical fixture must exist");
    let ok = verify_replay_fixture_from_path(&root, v15_path).expect("verify v15 fixture");
    assert!(ok.contains("PASS: 3600 frames verified"), "{ok}");
}

#[test]
fn fingerprint_and_state_hash_invariant_across_loaded_subset_and_order() {
    let chars_dir = Path::new("generated/characters");
    let stages_dir = Path::new("generated/stages");
    let assists_dir = Path::new("generated/assists");
    if !chars_dir.join("orochimaru/character.json").is_file() {
        return;
    }

    // Full registry (all 11 variants) vs subset loaded in reverse order (`killerbee` then `chad`)
    let reg_full = CharacterRegistry::load_default(chars_dir).expect("full chars");
    let mut reg_sub = CharacterRegistry::discover_metadata_only(chars_dir).expect("lazy");
    let k_sub = reg_sub.ensure_loaded("killerbee").expect("load killerbee");
    let c_sub = reg_sub.ensure_loaded("chad").expect("load chad");

    let stages = StageRegistry::load_default(stages_dir).expect("stages");
    let assists = AssistRegistry::load_default(assists_dir).expect("assists");

    let cfg = MatchConfig {
        schema_version: MATCH_STATE_VERSION,
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: "chad".into(),
        p2_character_id: "killerbee".into(),
        p1_assist_id: Some("kon".into()),
        p2_assist_id: Some("uryuu".into()),
        stage_id: "desert".into(),
        round_rules: RoundRulesConfig::default(),
        seed: 77,
        asset_fingerprint: 0,
    };
    let fp_full = cfg
        .validate_against_catalog(&reg_full.summaries, &stages, &assists)
        .unwrap()
        .expected_fingerprint;
    let fp_sub = cfg
        .validate_against_catalog(&reg_sub.summaries, &stages, &assists)
        .unwrap()
        .expected_fingerprint;
    assert_eq!(fp_full, fp_sub);

    // Mismatched sha256 on chad must trigger FingerprintMismatch
    let mut mutated = cfg.clone();
    mutated.asset_fingerprint = fp_full ^ 0xDEAD;
    assert!(matches!(
        mutated.validate_against_catalog(&reg_full.summaries, &stages, &assists),
        Err(MatchConfigError::FingerprintMismatch { .. })
    ));

    // Stepping MatchSimState on full registry vs reverse-ordered 2-character registry produces IDENTICAL state_hash!
    let c_full = reg_full.index_of("chad").unwrap();
    let k_full = reg_full.index_of("killerbee").unwrap();
    assert_ne!(k_full, k_sub); // array indices differ across subset vs full load order!

    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let mut s_full = MatchSimState::new_match_configured(
        c_full,
        k_full,
        st_cfg.clone(),
        Some(0),
        Some(1),
        &reg_full.variants,
        &assists.assists,
    );
    let mut s_sub = MatchSimState::new_match_configured(
        c_sub,
        k_sub,
        st_cfg,
        Some(0),
        Some(1),
        &reg_sub.variants,
        &assists.assists,
    );
    assert_eq!(s_full.state_hash(), s_sub.state_hash());

    for t in 0..300 {
        let inp = [
            FighterInput {
                right: t < 20,
                down: t == 30,
                attack_just_pressed: t == 30 || t == 90,
                bisha_just_pressed: t == 150,
                ..Default::default()
            },
            FighterInput {
                left: t < 20,
                up: t == 45,
                skill_just_pressed: t == 45,
                ..Default::default()
            },
        ];
        s_full.step_with_assists(inp, &reg_full.variants, &assists.assists);
        s_sub.step_with_assists(inp, &reg_sub.variants, &assists.assists);
        assert_eq!(
            s_full.state_hash(),
            s_sub.state_hash(),
            "tick {t} hash must stay invariant across CharacterRegistry variant indices"
        );
    }
}

#[test]
fn parity_reports_exist_for_all_tier2_characters_and_preserve_orochimaru_disclosure() {
    let reports_dir = Path::new("generated/reports");
    if !reports_dir.join("orochimaru_parity_report.json").is_file() {
        return;
    }

    for cid in [
        "ikkaku",
        "naruto_fourTail",
        "chad",
        "deidara_old",
        "killerbee",
        "orochimaru",
    ] {
        let rep_path = reports_dir.join(format!("{cid}_parity_report.json"));
        let tc_path = reports_dir.join(format!("{cid}_test_cases.json"));
        assert!(rep_path.is_file(), "missing {}", rep_path.display());
        assert!(tc_path.is_file(), "missing {}", tc_path.display());

        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(&rep_path).unwrap()).unwrap();
        assert_eq!(raw["character_id"].as_str(), Some(cid));
        assert_eq!(raw["unsupported_events_count"].as_u64(), Some(0));
        assert_eq!(
            raw["runtime_comparison_status"].as_str(),
            Some("Original Runtime Comparison Pending")
        );
    }

    let oro: Value = serde_json::from_str(
        &std::fs::read_to_string(reports_dir.join("orochimaru_parity_report.json")).unwrap(),
    )
    .unwrap();
    let entries = oro["entries"].as_array().unwrap();
    let atk_row = entries
        .iter()
        .find(|e| e["test_case"].as_str() == Some("attacker_hitbox_integrity"))
        .expect("orochimaru parity report must disclose empty SWF attacker hitboxes");
    assert_eq!(atk_row["result"].as_str(), Some("PARTIAL"));
    assert_eq!(atk_row["review_required"].as_bool(), Some(true));
}
