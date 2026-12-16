//! Phase 6A-5.2D/E: Aizen Shared Tall-Page Atlas Audit & Version Mismatch Matrix
//! (v3..=v9 Rejected, v10 Verified).

use bvn_native::asset_root::AssetRoot;
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::MatchConfig;
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::discovery::LanDiscoveryPacket;
use bvn_native::netcode::handshake::{LanHandshakeSpec, BUILD_COMPAT_ID, INPUT_PROTOCOL_VERSION};
use bvn_native::netcode::internet_peer::{
    InternetRole, PeerConnectionDescriptor, PeerIdentityKeypair,
};
use bvn_native::netcode::internet_transport::build_noise_prologue;
use bvn_native::netcode::lobby::{LobbyEnvelope, LobbyMessage, LOBBY_PROTOCOL_VERSION};
use bvn_native::netcode::replay_fixture::verify_replay_fixture_from_path;
use bvn_native::simulation::{MatchSimState, MATCH_STATE_VERSION};
use bvn_native::stage::StageRegistry;
use std::path::Path;

#[test]
fn aizen_atlas_uses_shared_tall_pages_under_gpu_bounds() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("aizen/atlas.json").is_file() {
        return;
    }
    let mut reg = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
    let idx = reg.ensure_loaded("aizen").unwrap();
    let aizen = reg.get(idx).unwrap();
    assert!(
        aizen.atlas.pages.len() <= 64,
        "aizen shared tall-page packing expected <= 64 pages, got {}",
        aizen.atlas.pages.len()
    );
    for p in &aizen.atlas.pages {
        assert!(
            p.width <= 2048,
            "page {} width {} exceeds 2048",
            p.page,
            p.width
        );
        assert!(
            p.height <= 8192,
            "page {} height {} exceeds 8192",
            p.page,
            p.height
        );
    }
}

#[test]
fn v12_protocol_mismatch_rejection_and_replay_fixtures_integrity() {
    assert_eq!(MATCH_STATE_VERSION, 15);
    let root = AssetRoot::resolve(Some(Path::new("."))).expect("asset root");

    let v15 = Path::new("tests/fixtures/bvn_3600f_replay_fixture_v15.json");
    assert!(v15.is_file(), "v15 canonical replay fixture must exist");
    let ok = verify_replay_fixture_from_path(&root, v15).expect("v15 fixture verify");
    assert!(ok.contains("PASS: 3600 frames verified"), "{ok}");

    // v3..v14 historical fixtures remain completely untouched and cleanly rejected
    for (rel, ver) in [
        ("tests/fixtures/bvn_3600f_replay_fixture.json", 3u32),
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
        let p = Path::new(rel);
        assert!(p.is_file(), "historical fixture {rel} must stay present");
        let err = verify_replay_fixture_from_path(&root, p).unwrap_err();
        assert!(
            err.contains(&format!("sim_version {ver} != local 15")),
            "unexpected error for v{ver}: {err}"
        );
    }

    // Verify all network envelopes reject v14 (and legacy v11)
    let tuning = RollbackTuningConfig::default();
    let chars = CharacterRegistry::discover_metadata_only(&root.generated_characters()).unwrap();
    let stages = StageRegistry::load_default(&root.generated_stages()).unwrap();
    let assists = AssistRegistry::load_default(&root.generated_assists()).unwrap();

    for old_ver in [11u32, 14] {
        let mut hs = LanHandshakeSpec::new(MatchConfig::default(), &tuning, 0, 1);
        hs.sim_version = old_ver;
        hs.snapshot_version = old_ver;
        assert!(hs
            .validate_against_local(0, &chars, &stages, &assists)
            .unwrap_err()
            .contains(&format!("{old_ver}/{old_ver} != local 15")));

        let keys = PeerIdentityKeypair::generate().unwrap();
        let mut desc = PeerConnectionDescriptor::build(
            101,
            InternetRole::Host,
            "127.0.0.1:17000".parse().unwrap(),
            keys.public_identity(),
            Some(60),
            Vec::new(),
        )
        .unwrap();
        desc.sim_version = old_ver;
        let now_s = desc.created_unix_s;
        assert!(desc
            .validate_for_connect(Some(InternetRole::Host), now_s + 1)
            .unwrap_err()
            .contains(&format!("sim_version {old_ver}")));

        let mut beacon = LanDiscoveryPacket::new(
            1,
            "Room".into(),
            17000,
            None,
            1,
            true,
            tuning.input_delay,
            tuning.max_prediction_window,
        );
        beacon.sim_version = old_ver;
        assert!(beacon
            .validate_compat()
            .unwrap_err()
            .contains(&format!("{old_ver} != 15")));

        let env = LobbyEnvelope {
            lobby_protocol_version: LOBBY_PROTOCOL_VERSION,
            build_compat: BUILD_COMPAT_ID.to_string(),
            sim_version: old_ver,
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
        assert!(env
            .validate_compatibility()
            .unwrap_err()
            .contains(&format!("{old_ver} != local 15")));
    }

    let p15 = build_noise_prologue(42);
    assert!(p15.windows(4).any(|w| w == 15u32.to_le_bytes()));
    assert!(!p15.windows(4).any(|w| w == 14u32.to_le_bytes()));
    assert_eq!(MatchSimState::default().version, 15);
}
