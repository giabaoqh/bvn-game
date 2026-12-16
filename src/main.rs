//! Native Bevy entrypoint for BVN Native Online (Phase 4E Game UI, Character/Assist/Stage Selection & Local Multiplayer).

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;
use bevy::window::{
    MonitorSelection, PresentMode, VideoModeSelection, WindowMode, WindowResolution,
};
use bvn_native::app_state::{
    run_startup_catalog_discovery, run_startup_catalog_discovery_at, AppState,
    AssetCatalogResource, MatchLoadingState, MatchSeriesState, MenuSelectionSession,
    StartupLaunchOptions,
};
use bvn_native::asset_root::{parse_asset_root_arg, AssetRoot};
use bvn_native::assist::AssistRegistry;
use bvn_native::audio::{
    dispatch_sim_audio_events, play_ui_sfx, setup_audio_scene, switch_bgm_path_at, sync_bgm_volume,
    AudioConfigResource, AudioEventDeduplicator, AudioHandlesResource, AudioManifest,
    BgmTrackMarker,
};
use bvn_native::config::{
    GameModeKind, MatchConfig, RoundRulesConfig, SettingsConfig, TrainingConfig, WindowDisplayMode,
};
use bvn_native::debug::{
    draw_debug_gizmos, setup_debug_ui, update_debug_ui, DebugOverlayConfig, EventLogResource,
};
use bvn_native::input::{sample_keyboard_input, AppControlInput, BufferedMatchInput};
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::input::{
    NetInput, BTN_ASSIST, BTN_ATTACK, BTN_BISHA, BTN_DASH, BTN_JUMP, BTN_LEFT, BTN_RIGHT,
    BTN_SKILL, BTN_WANKAI,
};
use bvn_native::netcode::lan_gui::{
    cleanup_lan_on_main_menu, poll_lan_loading_keepalive, setup_lan_connecting,
    setup_lan_disconnected, setup_lan_in_match, step_lan_fixed_simulation, update_lan_connecting,
    update_lan_disconnected, update_lan_status_and_pause_overlay, LanGuiModeConfig,
    LanSessionRuntime,
};
use bvn_native::netcode::lan_session::LanPlayerRole;
use bvn_native::netcode::replay_fixture::{
    export_replay_fixture_to_path, verify_replay_fixture_from_path,
};
use bvn_native::netcode::rollback::RollbackRoundState;
use bvn_native::netcode::session::run_synctest_scenario;
use bvn_native::netcode::BvnNetcodePlugin;
use bvn_native::rendering::{
    ensure_persistent_camera, reset_camera_to_origin, spawn_fighter_slot_entities,
    sync_fighter_sprites, sync_projectiles_and_nested_sprites, sync_stage_layers_and_camera,
    AssistRegistryResource, CharacterRegistryResource, DevClipPreviewState, MatchRuntimeState,
    StageRegistryResource,
};
use bvn_native::simulation::{FighterInput, MatchPhase, StageSimConfig, SIMULATION_HZ};
use bvn_native::stage::StageRegistry;
use bvn_native::ui::internet::{
    setup_create_internet_room, setup_internet_fallback, setup_internet_p2p_menu,
    setup_join_internet_room, update_create_internet_room, update_internet_fallback,
    update_internet_p2p_menu, update_join_internet_room, InternetUiState, ManualSignalingResource,
};
use bvn_native::ui::menus::{
    setup_assist_selection, setup_character_selection, setup_main_menu, setup_match_loading,
    setup_match_result, setup_pause_menu, setup_round_result, setup_settings_menu,
    setup_stage_selection, update_assist_selection, update_character_selection, update_main_menu,
    update_match_loading, update_match_result, update_pause_menu, update_round_result,
    update_settings_menu, update_stage_selection,
};
use bvn_native::ui::multiplayer::{
    cleanup_discovery_beacon, cleanup_discovery_listener, cleanup_multiplayer_resources,
    setup_connection_diagnostics, setup_discover_rooms, setup_host_room, setup_join_room,
    setup_multiplayer_menu, setup_network_settings, setup_room_lobby,
    update_connection_diagnostics, update_discover_rooms, update_host_room, update_join_room,
    update_multiplayer_menu, update_network_settings, update_room_lobby, DiscoveryBeaconResource,
    DiscoveryListenerResource, LobbyRuntimeResource, MultiplayerUiState,
};
use bvn_native::ui::navigation::UiTextFocus;
use bvn_native::ui::theme::update_responsive_ui_scale;
use bvn_native::ui::{cleanup_battle_hud, spawn_battle_hud, update_battle_hud, UiAssetsResource};
use std::path::Path;

fn parse_cli_args() -> StartupLaunchOptions {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut sel = StartupLaunchOptions::default();
    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1).cloned();
        match args[i].as_str() {
            "--p1" => {
                sel.p1 = next;
                sel.direct_match = true;
                i += 2;
            }
            "--p2" => {
                sel.p2 = next;
                sel.direct_match = true;
                i += 2;
            }
            "--stage" => {
                sel.stage = next;
                sel.direct_match = true;
                i += 2;
            }
            "--p1-assist" => {
                sel.p1_assist = next;
                sel.direct_match = true;
                i += 2;
            }
            "--p2-assist" => {
                sel.p2_assist = next;
                sel.direct_match = true;
                i += 2;
            }
            "--training" => {
                sel.training = true;
                sel.direct_match = true;
                i += 1;
            }
            "--direct" => {
                sel.direct_match = true;
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    sel
}

fn parse_synctest_cli() -> Option<Vec<usize>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut enabled = false;
    let mut custom_dist: Option<usize> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--synctest" | "--rollback-test" => {
                enabled = true;
                i += 1;
            }
            "--check-distance" => {
                if let Some(v) = args.get(i + 1).and_then(|s| s.parse::<usize>().ok()) {
                    custom_dist = Some(v);
                }
                i += 2;
            }
            _ => i += 1,
        }
    }
    if enabled {
        Some(match custom_dist {
            Some(d) => vec![d],
            None => vec![2, 4, 6, 8],
        })
    } else {
        None
    }
}

fn run_cli_synctest(distances: &[usize], asset_root: &AssetRoot) -> i32 {
    use bvn_native::character::CharacterRegistry;
    use bvn_native::simulation::MatchSimState;
    use std::collections::BTreeMap;

    let char_reg = match CharacterRegistry::load_default(&asset_root.generated_characters()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[synctest] failed to load characters: {e}");
            return 1;
        }
    };
    let assist_reg = match AssistRegistry::load_default(&asset_root.generated_assists()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[synctest] failed to load assists: {e}");
            return 1;
        }
    };
    let stage_reg = match StageRegistry::load_default(&asset_root.generated_stages()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[synctest] failed to load stages: {e}");
            return 1;
        }
    };

    let p1_idx = char_reg
        .variants
        .iter()
        .position(|v| v.character.id == "ichigo")
        .unwrap_or(0);
    let p2_idx = char_reg
        .variants
        .iter()
        .position(|v| v.character.id == "naruto")
        .unwrap_or(1.min(char_reg.variants.len().saturating_sub(1)));
    let p1_a = assist_reg.assists.iter().position(|a| a.assist.id == "kon");
    let p2_a = assist_reg
        .assists
        .iter()
        .position(|a| a.assist.id == "uryuu");
    // Pinned by id: `stages.first()` followed registry contents/order, which changed in 6B-1
    // (2 stages `desert`/`shuangji` -> 19 stages in map.xml order, first = `xianshi`).
    let stage_cfg = stage_reg
        .stages
        .iter()
        .find(|s| s.stage.id == "xianshi")
        .or_else(|| stage_reg.stages.first())
        .map(|s| StageSimConfig::from_stage(&s.stage, &s.floors))
        .unwrap_or_else(StageSimConfig::default_sandbox);

    // Deterministic scripted combat/projectile/assist/transform input sequence (1800 frames = 30s).
    let mut inputs = Vec::with_capacity(1800);
    for t in 0..1800usize {
        let mut b1 = 0u16;
        let mut b2 = 0u16;
        match t % 180 {
            0..=24 => b1 |= BTN_RIGHT,
            25..=32 => b1 |= BTN_ATTACK,
            40..=45 => b1 |= BTN_SKILL,
            60..=64 => b1 |= BTN_DASH | BTN_RIGHT,
            80..=85 => b1 |= BTN_JUMP | BTN_ATTACK,
            100..=104 => b1 |= BTN_ASSIST,
            120..=125 => b1 |= BTN_BISHA,
            150..=154 => b1 |= BTN_WANKAI,
            _ => {}
        }
        match (t + 45) % 160 {
            0..=20 => b2 |= BTN_LEFT,
            21..=28 => b2 |= BTN_ATTACK,
            45..=50 => b2 |= BTN_SKILL,
            70..=75 => b2 |= BTN_ASSIST,
            95..=100 => b2 |= BTN_BISHA,
            _ => {}
        }
        inputs.push([NetInput::from_bits(b1), NetInput::from_bits(b2)]);
    }

    let mut hashes_by_distance = BTreeMap::new();
    for &dist in distances {
        let sim = MatchSimState::new_match_configured(
            p1_idx,
            p2_idx,
            stage_cfg.clone(),
            p1_a,
            p2_a,
            &char_reg.variants,
            &assist_reg.assists,
        );
        let tuning = RollbackTuningConfig::synctest(dist);
        match run_synctest_scenario(
            sim,
            RollbackRoundState::default(),
            &tuning,
            &inputs,
            &char_reg.variants,
            &assist_reg.assists,
        ) {
            Ok(report) => {
                println!(
                    "[synctest] dist={} frames={} rollbacks={} max_dist={} hash={:#018x} avg_step={}us peak_resim={}us snap_bytes={} snap_struct={} snap_heap={} snap_json={} dup_entities={}",
                    report.check_distance,
                    report.frames_run,
                    report.rollback_count,
                    report.max_rollback_distance,
                    report.final_sim_hash,
                    report.avg_step_us,
                    report.peak_resim_us,
                    report.snapshot_bytes_est,
                    report.snapshot_struct_bytes,
                    report.snapshot_heap_est_bytes,
                    report.snapshot_serialized_json_bytes,
                    report.entity_report.duplicate_ids_found,
                );
                if report.entity_report.duplicate_ids_found {
                    eprintln!("[synctest] ERROR: duplicate entity IDs after rollback!");
                    return 1;
                }
                hashes_by_distance.insert(dist, report.final_sim_hash);
            }
            Err(e) => {
                eprintln!("[synctest] ERROR at dist={dist}: {e}");
                return 1;
            }
        }
    }

    let unique_hashes: std::collections::BTreeSet<u64> =
        hashes_by_distance.values().copied().collect();
    if unique_hashes.len() != 1 {
        eprintln!(
            "[synctest] ERROR: hash divergence across check distances: {:?}",
            hashes_by_distance
        );
        return 1;
    }
    println!(
        "[synctest] PASS: {} distance(s) converged identically (hash={:#018x})",
        distances.len(),
        unique_hashes.into_iter().next().unwrap_or(0)
    );
    0
}

struct LanCliOptions {
    is_host: bool,
    is_ref: bool,
    gui: bool,
    bind: String,
    peer: Option<String>,
    frames: usize,
    input_delay: usize,
    max_prediction: usize,
    timeout_ms: u64,
    p1: String,
    p2: String,
    stage: String,
    p1_assist: Option<String>,
    p2_assist: Option<String>,
    diag_log: Option<String>,
    input_script: Option<String>,
}

fn parse_lan_cli() -> Option<LanCliOptions> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut is_host = false;
    let mut is_join = false;
    let mut is_ref = false;
    let mut gui = false;
    let mut bind: Option<String> = None;
    let mut peer: Option<String> = None;
    let mut frames: usize = 600;
    let mut input_delay: usize = 2;
    let mut max_prediction: usize = 8;
    let mut timeout_ms: u64 = 10_000;
    let mut p1 = "ichigo".to_string();
    let mut p2 = "naruto".to_string();
    let mut stage = "shuangji".to_string();
    let mut p1_assist = Some("kon".to_string());
    let mut p2_assist = Some("uryuu".to_string());
    let mut diag_log: Option<String> = None;
    let mut input_script: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1).cloned();
        match args[i].as_str() {
            "--lan-host" => {
                is_host = true;
                i += 1;
            }
            "--lan-join" => {
                is_join = true;
                i += 1;
            }
            "--lan-ref" => {
                is_ref = true;
                i += 1;
            }
            "--gui" => {
                gui = true;
                i += 1;
            }
            "--bind" => {
                bind = next;
                i += 2;
            }
            "--peer" => {
                peer = next;
                i += 2;
            }
            "--frames" => {
                if let Some(v) = next.and_then(|s| s.parse().ok()) {
                    frames = v;
                }
                i += 2;
            }
            "--input-delay" => {
                if let Some(v) = next.and_then(|s| s.parse().ok()) {
                    input_delay = v;
                }
                i += 2;
            }
            "--max-prediction" => {
                if let Some(v) = next.and_then(|s| s.parse().ok()) {
                    max_prediction = v;
                }
                i += 2;
            }
            "--timeout-ms" => {
                if let Some(v) = next.and_then(|s| s.parse().ok()) {
                    timeout_ms = v;
                }
                i += 2;
            }
            "--p1" => {
                if let Some(v) = next {
                    p1 = v;
                }
                i += 2;
            }
            "--p2" => {
                if let Some(v) = next {
                    p2 = v;
                }
                i += 2;
            }
            "--stage" => {
                if let Some(v) = next {
                    stage = v;
                }
                i += 2;
            }
            "--p1-assist" => {
                p1_assist = next;
                i += 2;
            }
            "--p2-assist" => {
                p2_assist = next;
                i += 2;
            }
            "--diag-log" => {
                diag_log = next;
                i += 2;
            }
            "--input-script" => {
                input_script = next;
                i += 2;
            }
            _ => i += 1,
        }
    }
    if !is_host && !is_join && !is_ref {
        return None;
    }
    Some(LanCliOptions {
        is_host,
        is_ref,
        gui,
        bind: bind.unwrap_or_else(|| {
            if is_host {
                "127.0.0.1:7000".to_string()
            } else {
                "127.0.0.1:7001".to_string()
            }
        }),
        peer,
        frames,
        input_delay,
        max_prediction,
        timeout_ms,
        p1,
        p2,
        stage,
        p1_assist,
        p2_assist,
        diag_log,
        input_script,
    })
}

fn scripted_lan_inputs(
    role: bvn_native::netcode::lan_session::LanPlayerRole,
    frames: usize,
    script: Option<&str>,
) -> Vec<NetInput> {
    bvn_native::netcode::lan_session::scripted_net_inputs_named(role, frames, script)
}

fn run_cli_lan(opts: LanCliOptions, asset_root: &AssetRoot) -> i32 {
    use bvn_native::character::CharacterRegistry;
    use bvn_native::netcode::handshake::{
        run_guest_handshake, run_host_handshake, LanHandshakeSpec,
    };
    use bvn_native::netcode::lan_session::{
        build_lan_p2p_session, run_lan_headless_match, LanP2pDriver, LanPlayerRole,
    };
    use bvn_native::netcode::udp_transport::LanUdpSocket;
    use bvn_native::simulation::MatchSimState;
    use std::net::SocketAddr;
    use std::time::Duration;

    let char_reg = match CharacterRegistry::load_default(&asset_root.generated_characters()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[lan] failed to load characters: {e}");
            return 1;
        }
    };
    let assist_reg = match AssistRegistry::load_default(&asset_root.generated_assists()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[lan] failed to load assists: {e}");
            return 1;
        }
    };
    let stage_reg = match StageRegistry::load_default(&asset_root.generated_stages()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[lan] failed to load stages: {e}");
            return 1;
        }
    };

    let tuning = RollbackTuningConfig::default()
        .with_input_delay(opts.input_delay)
        .with_max_prediction_window(opts.max_prediction);

    if opts.is_ref {
        let p1_idx = char_reg
            .variants
            .iter()
            .position(|v| v.character.id == opts.p1)
            .unwrap_or(0);
        let p2_idx = char_reg
            .variants
            .iter()
            .position(|v| v.character.id == opts.p2)
            .unwrap_or(0);
        let stg_idx = stage_reg
            .stages
            .iter()
            .position(|s| s.stage.id == opts.stage)
            .unwrap_or(0);
        let p1_a = opts
            .p1_assist
            .as_ref()
            .and_then(|id| assist_reg.assists.iter().position(|a| a.assist.id == *id));
        let p2_a = opts
            .p2_assist
            .as_ref()
            .and_then(|id| assist_reg.assists.iter().position(|a| a.assist.id == *id));
        let stage_cfg = StageSimConfig::from_stage(
            &stage_reg.stages[stg_idx].stage,
            &stage_reg.stages[stg_idx].floors,
        );
        let sim = MatchSimState::new_match_configured(
            p1_idx,
            p2_idx,
            stage_cfg,
            p1_a,
            p2_a,
            &char_reg.variants,
            &assist_reg.assists,
        );
        let h_in = scripted_lan_inputs(
            LanPlayerRole::Host,
            opts.frames,
            opts.input_script.as_deref(),
        );
        let g_in = scripted_lan_inputs(
            LanPlayerRole::Guest,
            opts.frames,
            opts.input_script.as_deref(),
        );
        let combined: Vec<[NetInput; 2]> =
            h_in.into_iter().zip(g_in).map(|(a, b)| [a, b]).collect();
        let ref_tuning = RollbackTuningConfig::synctest(2).with_input_delay(opts.input_delay);
        return match run_synctest_scenario(
            sim,
            RollbackRoundState::default(),
            &ref_tuning,
            &combined,
            &char_reg.variants,
            &assist_reg.assists,
        ) {
            Ok(rep) => {
                println!(
                    "[lan-ref] frames={} target_frame={} target_hash={:#018x}",
                    rep.frames_run,
                    opts.frames - 1,
                    rep.final_sim_hash
                );
                0
            }
            Err(e) => {
                eprintln!("[lan-ref] failed: {e}");
                1
            }
        };
    }

    let mut socket = match LanUdpSocket::bind_str(&opts.bind) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[lan] bind error: {e}");
            return 1;
        }
    };
    let timeout = Duration::from_millis(opts.timeout_ms);

    let mut cfg = MatchConfig {
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: opts.p1.clone(),
        p2_character_id: opts.p2.clone(),
        p1_assist_id: opts.p1_assist.clone(),
        p2_assist_id: opts.p2_assist.clone(),
        stage_id: opts.stage.clone(),
        ..MatchConfig::default()
    };
    let validated = match cfg.validate_against_catalog(&char_reg.summaries, &stage_reg, &assist_reg)
    {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[lan] invalid MatchConfig: {e}");
            return 1;
        }
    };
    let local_fp = validated.expected_fingerprint;
    cfg.asset_fingerprint = local_fp;

    let role = if opts.is_host {
        LanPlayerRole::Host
    } else {
        LanPlayerRole::Guest
    };

    let agreed = if opts.is_host {
        let session_id = 0x5B01_0000_0000_0001_u64;
        let spec = LanHandshakeSpec::new(cfg, &tuning, local_fp, session_id);
        match run_host_handshake(&mut socket, spec, timeout) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("[lan-host] handshake failed: {e}");
                return 1;
            }
        }
    } else {
        let Some(peer_str) = opts.peer else {
            eprintln!("[lan-join] --peer <ip:port> is required");
            return 1;
        };
        let peer_addr: SocketAddr = match peer_str.parse() {
            Ok(a) => a,
            Err(e) => {
                eprintln!("[lan-join] invalid --peer '{peer_str}': {e}");
                return 1;
            }
        };
        match run_guest_handshake(
            &mut socket,
            peer_addr,
            0,
            &char_reg,
            &stage_reg,
            &assist_reg,
            timeout,
        ) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("[lan-join] handshake failed: {e}");
                return 1;
            }
        }
    };

    let cfg = &agreed.spec.match_config;
    let sim_p1 = char_reg
        .variants
        .iter()
        .position(|v| v.character.id == cfg.p1_character_id)
        .unwrap_or(0);
    let sim_p2 = char_reg
        .variants
        .iter()
        .position(|v| v.character.id == cfg.p2_character_id)
        .unwrap_or(0);
    let sim_stg = stage_reg
        .stages
        .iter()
        .position(|s| s.stage.id == cfg.stage_id)
        .unwrap_or(0);
    let sim_p1_a = cfg
        .p1_assist_id
        .as_ref()
        .and_then(|id| assist_reg.assists.iter().position(|a| a.assist.id == *id));
    let sim_p2_a = cfg
        .p2_assist_id
        .as_ref()
        .and_then(|id| assist_reg.assists.iter().position(|a| a.assist.id == *id));
    let stage_cfg = StageSimConfig::from_stage(
        &stage_reg.stages[sim_stg].stage,
        &stage_reg.stages[sim_stg].floors,
    );
    let sim = MatchSimState::new_match_configured(
        sim_p1,
        sim_p2,
        stage_cfg,
        sim_p1_a,
        sim_p2_a,
        &char_reg.variants,
        &assist_reg.assists,
    );

    let session = match build_lan_p2p_session(
        role,
        agreed.peer_addr,
        socket,
        &tuning,
        Duration::from_millis(5000),
    ) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[lan] P2PSession init failed: {e}");
            return 1;
        }
    };
    let mut driver = LanP2pDriver::new(session, sim, RollbackRoundState::default(), role, tuning);
    let diag_log_path = opts.diag_log.clone();
    if diag_log_path.is_some() {
        driver.host.enable_diagnostics = true;
    }
    let inputs = scripted_lan_inputs(role, opts.frames, opts.input_script.as_deref());
    let match_timeout = Duration::from_secs(((opts.frames / 60) as u64 + 15).max(20));

    match run_lan_headless_match(
        driver,
        &inputs,
        &char_reg.variants,
        &assist_reg.assists,
        timeout,
        match_timeout,
    ) {
        Ok(rep) => {
            if let Some(path) = diag_log_path {
                if let Ok(mut f) = std::fs::File::create(&path) {
                    use std::io::Write;
                    for rec in &rep.diag_records {
                        if let Ok(line) = serde_json::to_string(rec) {
                            let _ = writeln!(f, "{line}");
                        }
                    }
                }
            }
            println!(
                "[lan] role={} frames={} confirmed={} target_frame={} target_hash={:#018x} rollbacks={} max_dist={} desyncs={} rtt={} local_behind={:?} remote_behind={:?} send_q={:?} dup_entities={} p1_s3={} p2_s3={}",
                rep.role.label(),
                rep.frames_advanced,
                rep.confirmed_frame,
                rep.target_frame,
                rep.target_frame_hash,
                rep.rollback_count,
                rep.max_rollback_distance,
                rep.desync_count,
                rep.stats.rtt_display(),
                rep.stats.local_frames_behind,
                rep.stats.remote_frames_behind,
                rep.stats.send_queue_len,
                rep.entity_report.duplicate_ids_found,
                rep.p1_stance3_ticks,
                rep.p2_stance3_ticks,
            );
            if rep.desync_count > 0 || rep.entity_report.duplicate_ids_found {
                1
            } else {
                0
            }
        }
        Err(e) => {
            eprintln!("[lan] match failed: {e}");
            1
        }
    }
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let cli_asset_root = parse_asset_root_arg(&raw_args);
    let asset_root = match AssetRoot::resolve(cli_asset_root.as_deref()) {
        Ok(r) => {
            println!(
                "[asset-root] resolved={} (source={})",
                r.root.display(),
                r.source
            );
            r
        }
        Err(e) => {
            eprintln!("[asset-root-error] {e}");
            std::process::exit(1);
        }
    };

    if let Some(idx) = raw_args.iter().position(|a| a == "--export-replay-fixture") {
        let out_path = raw_args
            .get(idx + 1)
            .filter(|s| !s.starts_with("--"))
            .map(Path::new)
            .unwrap_or_else(|| Path::new("tests/fixtures/bvn_3600f_replay_fixture_v15.json"));
        match export_replay_fixture_to_path(&asset_root, out_path) {
            Ok(f) => {
                println!(
                    "[replay-fixture] exported {} ({} frames, final_hash={:#018x}, final_checksum={})",
                    out_path.display(),
                    f.total_frames,
                    f.final_sim_hash,
                    f.final_checksum_hex
                );
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("[replay-fixture-error] {e}");
                std::process::exit(1);
            }
        }
    }
    if let Some(idx) = raw_args.iter().position(|a| a == "--verify-replay-fixture") {
        let Some(in_path) = raw_args.get(idx + 1) else {
            eprintln!("[replay-fixture-error] --verify-replay-fixture requires <path>");
            std::process::exit(1);
        };
        match verify_replay_fixture_from_path(&asset_root, Path::new(in_path)) {
            Ok(summary) => {
                println!("[replay-fixture] {summary}");
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("[replay-fixture-error] {e}");
                std::process::exit(1);
            }
        }
    }

    if let Some(distances) = parse_synctest_cli() {
        std::process::exit(run_cli_synctest(&distances, &asset_root));
    }
    if let Some(internet_opts) = bvn_native::netcode::internet_cli::parse_internet_cli(&raw_args) {
        std::process::exit(bvn_native::netcode::internet_cli::run_cli_internet(
            internet_opts,
            &asset_root,
        ));
    }
    let mut lan_gui_cfg: Option<LanGuiModeConfig> = None;
    if let Some(lan_opts) = parse_lan_cli() {
        if !lan_opts.gui {
            std::process::exit(run_cli_lan(lan_opts, &asset_root));
        }
        let role = if lan_opts.is_host {
            LanPlayerRole::Host
        } else {
            LanPlayerRole::Guest
        };
        let peer_addr = match (&role, lan_opts.peer.as_ref()) {
            (LanPlayerRole::Guest, Some(p)) => match p.parse() {
                Ok(a) => Some(a),
                Err(e) => {
                    eprintln!("[lan-gui] invalid --peer '{p}': {e}");
                    std::process::exit(1);
                }
            },
            (LanPlayerRole::Guest, None) => {
                eprintln!("[lan-gui] --lan-join --gui requires --peer <ip:port>");
                std::process::exit(1);
            }
            (LanPlayerRole::Host, _) => None,
        };
        lan_gui_cfg = Some(LanGuiModeConfig {
            role,
            bind_addr: lan_opts.bind,
            peer_addr,
            tuning: RollbackTuningConfig::default()
                .with_input_delay(lan_opts.input_delay)
                .with_max_prediction_window(lan_opts.max_prediction),
            timeout: std::time::Duration::from_millis(lan_opts.timeout_ms),
            p1: lan_opts.p1,
            p2: lan_opts.p2,
            stage: lan_opts.stage,
            p1_assist: lan_opts.p1_assist,
            p2_assist: lan_opts.p2_assist,
        });
    }
    let cli = parse_cli_args();
    let (settings, settings_warn) = SettingsConfig::load_or_default();
    if let Some(w) = settings_warn {
        eprintln!("[settings-warning] {w}");
    }

    let (audio_manifest, audio_warnings) =
        AudioManifest::load_or_default(&asset_root.generated_audio_manifest());
    for warning in &audio_warnings {
        eprintln!("[audio-warning] {warning}");
    }
    let mut audio_cfg = AudioConfigResource::from_manifest(audio_manifest, audio_warnings);
    audio_cfg.master_volume = settings.master_volume;
    audio_cfg.bgm_volume = settings.bgm_volume;
    audio_cfg.sfx_volume = settings.sfx_volume;
    audio_cfg.muted = settings.muted;

    let win_mode = match settings.display_mode {
        WindowDisplayMode::Windowed => WindowMode::Windowed,
        WindowDisplayMode::BorderlessFullscreen => {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        }
        WindowDisplayMode::Fullscreen => {
            WindowMode::Fullscreen(MonitorSelection::Current, VideoModeSelection::Current)
        }
    };
    let present_mode = if settings.vsync {
        PresentMode::AutoVsync
    } else {
        PresentMode::AutoNoVsync
    };
    let img_plugin = if settings.pixel_art_filtering {
        ImagePlugin::default_nearest()
    } else {
        ImagePlugin::default_linear()
    };

    let window_title = match lan_gui_cfg.as_ref().map(|c| c.role) {
        Some(LanPlayerRole::Host) => "BVN Native Online — LAN Host (P1)",
        Some(LanPlayerRole::Guest) => "BVN Native Online — LAN Guest (P2)",
        None => "BVN Native Online",
    };

    let mut app = App::new();
    let asset_file_path = asset_root.bevy_file_path();
    app.insert_resource(asset_root);
    if let Some(lan_cfg) = lan_gui_cfg {
        app.insert_resource(lan_cfg);
    }
    app.add_plugins((
        DefaultPlugins
            .set(AssetPlugin {
                file_path: asset_file_path,
                ..default()
            })
            .set(img_plugin)
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: window_title.into(),
                    resolution: WindowResolution::new(
                        settings.resolution[0],
                        settings.resolution[1],
                    ),
                    resizable: true,
                    mode: win_mode,
                    present_mode,
                    ..default()
                }),
                ..default()
            }),
        FrameTimeDiagnosticsPlugin::default(),
        BvnNetcodePlugin,
    ))
    .init_state::<AppState>()
    .insert_resource(Time::<Fixed>::from_hz(SIMULATION_HZ as f64))
    .insert_resource(ClearColor(Color::srgb(0.06, 0.07, 0.11)))
    .insert_resource(cli)
    .insert_resource(settings)
    .insert_resource(audio_cfg)
    .init_resource::<AudioEventDeduplicator>()
    .init_resource::<BufferedMatchInput>()
    .init_resource::<AppControlInput>()
    .init_resource::<UiTextFocus>()
    .init_resource::<MenuSelectionSession>()
    .init_resource::<MultiplayerUiState>()
    .init_resource::<InternetUiState>()
    .init_resource::<ManualSignalingResource>()
    .init_resource::<LobbyRuntimeResource>()
    .init_resource::<DiscoveryBeaconResource>()
    .init_resource::<DiscoveryListenerResource>()
    .init_resource::<MatchLoadingState>()
    .init_resource::<MatchSeriesState>()
    .init_resource::<TrainingConfig>()
    .init_resource::<DebugOverlayConfig>()
    .init_resource::<EventLogResource>()
    .add_systems(Startup, (setup_audio_scene, setup_debug_ui))
    // Boot & Asset Validation
    .add_systems(OnEnter(AppState::Boot), system_boot)
    .add_systems(OnEnter(AppState::AssetValidation), system_asset_validation)
    // Main Menu
    .add_systems(
        OnEnter(AppState::MainMenu),
        (
            cleanup_lan_on_main_menu,
            cleanup_multiplayer_resources,
            reset_camera_to_origin,
            cleanup_battle_hud,
            setup_main_menu,
            sync_state_bgm,
        ),
    )
    .add_systems(
        Update,
        update_main_menu.run_if(in_state(AppState::MainMenu)),
    )
    // LAN Multiplayer Menu, Host, Join, Room Lobby, Discovery, Network Settings (Phase 5B-3)
    .add_systems(
        OnEnter(AppState::MultiplayerMenu),
        (setup_multiplayer_menu, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_multiplayer_menu.run_if(in_state(AppState::MultiplayerMenu)),
    )
    // Experimental Internet P2P Manual Invite / Reply UI (Phase 5C-3)
    .add_systems(
        OnEnter(AppState::InternetP2pMenu),
        (setup_internet_p2p_menu, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_internet_p2p_menu.run_if(in_state(AppState::InternetP2pMenu)),
    )
    .add_systems(
        OnEnter(AppState::CreateInternetRoom),
        (setup_create_internet_room, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_create_internet_room.run_if(in_state(AppState::CreateInternetRoom)),
    )
    .add_systems(
        OnEnter(AppState::JoinInternetRoom),
        (setup_join_internet_room, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_join_internet_room.run_if(in_state(AppState::JoinInternetRoom)),
    )
    .add_systems(
        OnEnter(AppState::InternetFallback),
        (setup_internet_fallback, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_internet_fallback.run_if(in_state(AppState::InternetFallback)),
    )
    .add_systems(
        OnEnter(AppState::HostRoom),
        (setup_host_room, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_host_room.run_if(in_state(AppState::HostRoom)),
    )
    .add_systems(
        OnEnter(AppState::JoinRoom),
        (setup_join_room, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_join_room.run_if(in_state(AppState::JoinRoom)),
    )
    .add_systems(
        OnEnter(AppState::DiscoverRooms),
        (setup_discover_rooms, sync_state_bgm),
    )
    .add_systems(OnExit(AppState::DiscoverRooms), cleanup_discovery_listener)
    .add_systems(
        Update,
        update_discover_rooms.run_if(in_state(AppState::DiscoverRooms)),
    )
    .add_systems(
        OnEnter(AppState::RoomLobby),
        (setup_room_lobby, sync_state_bgm),
    )
    .add_systems(OnExit(AppState::RoomLobby), cleanup_discovery_beacon)
    .add_systems(
        Update,
        update_room_lobby.run_if(in_state(AppState::RoomLobby)),
    )
    .add_systems(
        OnEnter(AppState::NetworkSettings),
        (setup_network_settings, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_network_settings.run_if(in_state(AppState::NetworkSettings)),
    )
    .add_systems(
        OnEnter(AppState::ConnectionDiagnostics),
        (setup_connection_diagnostics, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_connection_diagnostics.run_if(in_state(AppState::ConnectionDiagnostics)),
    )
    // LAN Connecting & Disconnected (Phase 5B-2)
    .add_systems(
        OnEnter(AppState::LanConnecting),
        (setup_lan_connecting, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_lan_connecting.run_if(in_state(AppState::LanConnecting)),
    )
    .add_systems(
        OnEnter(AppState::LanDisconnected),
        (setup_lan_disconnected, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_lan_disconnected.run_if(in_state(AppState::LanDisconnected)),
    )
    // Character Selection
    .add_systems(
        OnEnter(AppState::CharacterSelection),
        (
            reset_camera_to_origin,
            cleanup_battle_hud,
            setup_character_selection,
            sync_state_bgm,
        ),
    )
    .add_systems(
        Update,
        update_character_selection.run_if(in_state(AppState::CharacterSelection)),
    )
    // Assist Selection
    .add_systems(
        OnEnter(AppState::AssistSelection),
        (setup_assist_selection, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_assist_selection.run_if(in_state(AppState::AssistSelection)),
    )
    // Stage Selection
    .add_systems(
        OnEnter(AppState::StageSelection),
        (setup_stage_selection, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_stage_selection.run_if(in_state(AppState::StageSelection)),
    )
    // Match Loading
    .add_systems(
        OnEnter(AppState::MatchLoading),
        (setup_match_loading, sync_state_bgm),
    )
    .add_systems(
        Update,
        (update_match_loading, poll_lan_loading_keepalive).run_if(in_state(AppState::MatchLoading)),
    )
    // InMatch (Simulation + Rendering + Battle HUD; LAN uses GGRS single authority)
    .add_systems(
        OnEnter(AppState::InMatch),
        (
            spawn_fighter_slot_entities,
            setup_lan_in_match,
            spawn_battle_hud,
            sync_state_bgm,
        )
            .chain(),
    )
    .add_systems(
        FixedUpdate,
        (
            step_fixed_simulation
                .run_if(in_state(AppState::InMatch))
                .run_if(not(resource_exists::<LanSessionRuntime>)),
            step_lan_fixed_simulation
                .run_if(in_state(AppState::InMatch))
                .run_if(resource_exists::<LanSessionRuntime>),
        ),
    )
    .add_systems(
        Update,
        (
            check_match_round_transitions.run_if(not(resource_exists::<LanSessionRuntime>)),
            update_lan_status_and_pause_overlay
                .run_if(in_state(AppState::InMatch))
                .run_if(resource_exists::<LanSessionRuntime>),
            sync_stage_layers_and_camera,
            sync_fighter_sprites,
            sync_projectiles_and_nested_sprites,
            update_battle_hud,
            dispatch_sim_audio_events,
        )
            .chain()
            .run_if(is_in_active_match),
    )
    // Paused
    .add_systems(OnEnter(AppState::Paused), setup_pause_menu)
    .add_systems(Update, update_pause_menu.run_if(in_state(AppState::Paused)))
    // RoundResult & MatchResult
    .add_systems(OnEnter(AppState::RoundResult), setup_round_result)
    .add_systems(
        Update,
        update_round_result.run_if(in_state(AppState::RoundResult)),
    )
    .add_systems(
        OnEnter(AppState::MatchResult),
        (setup_match_result, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_match_result.run_if(in_state(AppState::MatchResult)),
    )
    // Settings
    .add_systems(
        OnEnter(AppState::Settings),
        (setup_settings_menu, sync_state_bgm),
    )
    .add_systems(
        Update,
        update_settings_menu.run_if(in_state(AppState::Settings)),
    )
    // Global Input, Audio Volume Sync & Developer Debug Controls
    .add_systems(
        Update,
        (
            sample_keyboard_input,
            handle_global_app_controls,
            sync_bgm_volume,
            update_responsive_ui_scale,
            update_debug_ui,
            draw_debug_gizmos,
        )
            .chain(),
    )
    .run();
}

fn is_in_active_match(state: Res<State<AppState>>) -> bool {
    matches!(
        state.get(),
        AppState::InMatch | AppState::Paused | AppState::RoundResult | AppState::MatchResult
    )
}

fn system_boot(
    mut commands: Commands,
    existing_cam: Query<Entity, With<Camera2d>>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    ensure_persistent_camera(commands.reborrow(), existing_cam);
    next_state.set(AppState::AssetValidation);
}

#[allow(clippy::too_many_arguments)]
fn system_asset_validation(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    asset_root: Option<Res<AssetRoot>>,
    cli: Res<StartupLaunchOptions>,
    lan_gui: Option<Res<LanGuiModeConfig>>,
    mut session: ResMut<MenuSelectionSession>,
    mut loading: ResMut<MatchLoadingState>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    let catalog = match asset_root.as_deref() {
        Some(root) => run_startup_catalog_discovery_at(root),
        None => run_startup_catalog_discovery(),
    };
    for w in &catalog.warnings {
        eprintln!("[asset-warning] {w}");
    }
    for err in &catalog.validation_errors {
        eprintln!("[asset-error] {err}");
    }

    let stages_dir = asset_root
        .as_deref()
        .map(|r| r.generated_stages())
        .unwrap_or_else(|| Path::new("generated/stages").to_path_buf());
    let assists_dir = asset_root
        .as_deref()
        .map(|r| r.generated_assists())
        .unwrap_or_else(|| Path::new("generated/assists").to_path_buf());
    let stage_reg = StageRegistry::load_default(&stages_dir).unwrap_or_default();
    let assist_reg = AssistRegistry::load_default(&assists_dir).unwrap_or_default();

    session.build_character_slots(&catalog.char_summaries);
    session.build_assist_slots(&assist_reg);

    let ui_assets =
        UiAssetsResource::load_from_catalog_at(&catalog, &asset_server, asset_root.as_deref());
    commands.insert_resource(ui_assets);
    commands.insert_resource(StageRegistryResource(stage_reg.clone()));
    commands.insert_resource(AssistRegistryResource(assist_reg.clone()));
    commands.insert_resource(catalog.clone());

    if lan_gui.is_some() && catalog.validation_errors.is_empty() {
        next_state.set(AppState::LanConnecting);
        return;
    }

    if cli.direct_match && catalog.validation_errors.is_empty() {
        let mode = if cli.training {
            GameModeKind::Training
        } else {
            GameModeKind::LocalMultiplayer
        };
        let p1_char = cli
            .p1
            .clone()
            .filter(|id| catalog.char_summaries.iter().any(|c| c.id == *id))
            .unwrap_or_else(|| {
                catalog
                    .char_summaries
                    .first()
                    .map(|c| c.id.clone())
                    .unwrap_or_else(|| "ichigo".into())
            });
        let p2_char = cli
            .p2
            .clone()
            .filter(|id| catalog.char_summaries.iter().any(|c| c.id == *id))
            .unwrap_or_else(|| {
                if catalog.char_summaries.iter().any(|c| c.id == "naruto") {
                    "naruto".into()
                } else {
                    catalog
                        .char_summaries
                        .get(1)
                        .or_else(|| catalog.char_summaries.first())
                        .map(|c| c.id.clone())
                        .unwrap_or_else(|| "ichigo".into())
                }
            });
        let stage_id = cli
            .stage
            .clone()
            .filter(|id| stage_reg.index_of(id).is_some())
            .unwrap_or_else(|| {
                if stage_reg.index_of("shuangji").is_some() {
                    "shuangji".into()
                } else {
                    stage_reg
                        .stages
                        .first()
                        .map(|s| s.stage.id.clone())
                        .unwrap_or_else(|| "desert".into())
                }
            });
        let p1_assist = cli
            .p1_assist
            .clone()
            .filter(|id| assist_reg.index_of(id).is_some())
            .or_else(|| assist_reg.assists.first().map(|a| a.assist.id.clone()));
        let p2_assist = cli
            .p2_assist
            .clone()
            .filter(|id| assist_reg.index_of(id).is_some())
            .or_else(|| {
                assist_reg
                    .assists
                    .get(1)
                    .or_else(|| assist_reg.assists.first())
                    .map(|a| a.assist.id.clone())
            });

        let cfg = MatchConfig {
            mode,
            p1_character_id: p1_char,
            p2_character_id: p2_char,
            p1_assist_id: p1_assist,
            p2_assist_id: p2_assist,
            stage_id,
            round_rules: RoundRulesConfig::for_mode(mode),
            ..Default::default()
        };
        session.mode = mode;
        session.pending_match_config = cfg.clone();
        if let Err(err) = loading.prepare_for_config(&cfg, &catalog.char_summaries) {
            loading.error = Some(err.to_string());
        }
        next_state.set(AppState::MatchLoading);
    } else if !catalog.validation_errors.is_empty() {
        loading.error = Some(catalog.validation_errors.join("\n"));
        next_state.set(AppState::MatchLoading);
    } else {
        next_state.set(AppState::MainMenu);
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_state_bgm(
    mut commands: Commands,
    state: Res<State<AppState>>,
    asset_server: Res<AssetServer>,
    audio_cfg: Res<AudioConfigResource>,
    mut audio_handles: Option<ResMut<AudioHandlesResource>>,
    existing_bgm: Query<Entity, With<BgmTrackMarker>>,
    runtime: Option<Res<MatchRuntimeState>>,
    stage_reg: Option<Res<StageRegistryResource>>,
    char_reg: Option<Res<CharacterRegistryResource>>,
    ui_catalog: Option<Res<AssetCatalogResource>>,
    asset_root: Option<Res<AssetRoot>>,
) {
    let Some(ref mut handles) = audio_handles else {
        return;
    };
    let manifest_bgm = ui_catalog.as_ref().and_then(|c| c.ui_manifest.as_ref());
    let desired: Option<String> = match state.get() {
        AppState::MainMenu
        | AppState::MultiplayerMenu
        | AppState::InternetP2pMenu
        | AppState::CreateInternetRoom
        | AppState::JoinInternetRoom
        | AppState::InternetFallback
        | AppState::HostRoom
        | AppState::JoinRoom
        | AppState::DiscoverRooms
        | AppState::NetworkSettings
        | AppState::ConnectionDiagnostics
        | AppState::LanConnecting
        | AppState::LanDisconnected => Some(
            manifest_bgm
                .and_then(|m| m.bgm.get("menu").cloned())
                .unwrap_or_else(|| "imported/assets/bgm/op.mp3".into()),
        ),
        AppState::CharacterSelection
        | AppState::AssistSelection
        | AppState::StageSelection
        | AppState::RoomLobby => Some(
            manifest_bgm
                .and_then(|m| m.bgm.get("select").cloned())
                .unwrap_or_else(|| "imported/assets/bgm/select.mp3".into()),
        ),
        AppState::MatchLoading => Some(
            manifest_bgm
                .and_then(|m| m.bgm.get("loading").cloned())
                .unwrap_or_else(|| "imported/assets/bgm/loading.mp3".into()),
        ),
        AppState::Settings => Some(
            manifest_bgm
                .and_then(|m| m.bgm.get("settings").cloned())
                .unwrap_or_else(|| "imported/assets/bgm/back.mp3".into()),
        ),
        AppState::MatchResult => Some(
            manifest_bgm
                .and_then(|m| m.bgm.get("winner").cloned())
                .unwrap_or_else(|| "imported/assets/bgm/win.mp3".into()),
        ),
        AppState::InMatch | AppState::Paused | AppState::RoundResult => {
            // Prefer stage BGM, or P1 character BGM cleanly resolved from manifest
            let st_url = runtime.as_ref().and_then(|rt| {
                stage_reg
                    .as_ref()
                    .and_then(|sr| sr.0.get_by_id(&rt.sim.stage.stage_id))
                    .and_then(|(_, s)| s.stage.bgm.clone())
            });
            let p1_url = runtime.as_ref().and_then(|rt| {
                char_reg
                    .as_ref()
                    .and_then(|cr| cr.0.get(rt.sim.fighters[0].variant_index))
                    .and_then(|v| v.character.bgm.clone())
            });
            p1_url
                .as_ref()
                .and_then(|b| audio_cfg.manifest.resolve_bgm_path(&b.url))
                .or_else(|| {
                    st_url
                        .as_deref()
                        .and_then(|u| audio_cfg.manifest.resolve_bgm_path(u))
                })
                .or_else(|| {
                    audio_cfg
                        .manifest
                        .resolve_bgm_path("bgm/character/ichigo.mp3")
                })
                .map(str::to_string)
        }
        AppState::Boot | AppState::AssetValidation => None,
    };
    switch_bgm_path_at(
        &mut commands,
        &asset_server,
        &audio_cfg,
        handles,
        &existing_bgm,
        desired.as_deref(),
        asset_root.as_deref(),
    );
}

#[allow(clippy::too_many_arguments)]
fn step_fixed_simulation(
    mut runtime: Option<ResMut<MatchRuntimeState>>,
    mut dev_preview: Option<ResMut<DevClipPreviewState>>,
    mut sim_buf: ResMut<BufferedMatchInput>,
    registry: Option<Res<CharacterRegistryResource>>,
    assist_reg: Option<Res<AssistRegistryResource>>,
    match_cfg: Option<Res<MatchConfig>>,
    mut training: ResMut<TrainingConfig>,
    mut series: ResMut<MatchSeriesState>,
    mut event_log: ResMut<EventLogResource>,
) {
    let (Some(ref mut runtime), Some(ref mut dev_preview), Some(registry), Some(assist_reg)) = (
        runtime.as_mut(),
        dev_preview.as_mut(),
        registry.as_ref(),
        assist_reg.as_ref(),
    ) else {
        let _ = sim_buf.drain_for_tick();
        return;
    };
    if runtime.paused {
        let _ = sim_buf.drain_for_tick();
        return;
    }

    let inputs = sim_buf.drain_for_tick();
    let p1 = inputs[0];
    if dev_preview.active
        && (p1.left
            || p1.right
            || p1.down
            || p1.jump_just_pressed
            || p1.dash_just_pressed
            || p1.attack_just_pressed
            || p1.skill_just_pressed
            || p1.bisha_just_pressed
            || p1.assist_just_pressed)
    {
        dev_preview.active = false;
    }

    if dev_preview.active {
        let v_idx = runtime.sim.fighters[0].variant_index;
        if let Some(variant) = registry.0.get(v_idx) {
            let _ = dev_preview.anim.step_60hz_tick(&variant.animations.clips);
        }
        return;
    }

    let step_outputs =
        runtime
            .sim
            .step_with_assists(inputs, &registry.0.variants, &assist_reg.0.assists);
    for out in &step_outputs {
        for key in event_log.0.dispatch(&out.triggered_events) {
            warn!("Unsupported AnimationEvent encountered: {key}");
        }
    }

    series.update_combos_from_sim(&runtime.sim);

    // Training Mode recovery rules (`TrainingCtrler.as`: 2s out of hurtstun recovers HP/Qi/FZ)
    if match_cfg
        .as_ref()
        .is_some_and(|c| c.mode == GameModeKind::Training)
    {
        apply_training_mode_rules(&mut runtime.sim, &mut training);
    }
}

fn apply_training_mode_rules(
    sim: &mut bvn_native::simulation::MatchSimState,
    training: &mut TrainingConfig,
) {
    // Keep Training timer unlocked (`FightTime = -1`) and prevent KO stuck state
    sim.round_timer_secs = -1;
    if matches!(sim.phase, MatchPhase::RoundOver { .. }) {
        sim.phase = MatchPhase::Fighting;
    }
    for (idx, f) in sim.fighters.iter_mut().enumerate() {
        if training.infinite_resources {
            f.qi = f.qi_max;
            f.fzqi_fp = f.fzqi_max_fp;
        }
        if f.state.is_hurting() {
            training.idle_recovery_ticks[idx] = 0;
        } else {
            training.idle_recovery_ticks[idx] = training.idle_recovery_ticks[idx].saturating_add(1);
            if training.idle_recovery_ticks[idx] >= 120 {
                if training.recover_hp && f.hp < f.hp_max {
                    f.hp = f.hp_max;
                }
                if training.recover_qi && f.qi < f.qi_max {
                    f.qi = f.qi_max;
                }
                if training.recover_fzqi && f.fzqi_fp < f.fzqi_max_fp {
                    f.fzqi_fp = f.fzqi_max_fp;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn check_match_round_transitions(
    mut commands: Commands,
    state: Res<State<AppState>>,
    runtime: Option<Res<MatchRuntimeState>>,
    cfg: Option<Res<MatchConfig>>,
    mut series: ResMut<MatchSeriesState>,
    audio_cfg: Res<AudioConfigResource>,
    audio_handles: Option<Res<AudioHandlesResource>>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    if *state.get() != AppState::InMatch {
        return;
    }
    let Some(runtime) = runtime else {
        return;
    };
    let wins_needed = cfg.as_ref().map(|c| c.round_rules.wins_to_win).unwrap_or(2);
    if wins_needed == 0 {
        return; // Endless / Training mode never exits via round-over
    }
    if let MatchPhase::RoundOver { winner } = runtime.sim.phase {
        play_ui_sfx(&mut commands, &audio_cfg, audio_handles.as_deref(), "ko");
        let match_done = series.record_round_result(winner, wins_needed);
        if match_done {
            play_ui_sfx(
                &mut commands,
                &audio_cfg,
                audio_handles.as_deref(),
                "gameover",
            );
            next_state.set(AppState::MatchResult);
        } else {
            next_state.set(AppState::RoundResult);
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[derive(bevy::ecs::system::SystemParam)]
struct DevControlRegistries<'w> {
    registry: Option<Res<'w, CharacterRegistryResource>>,
    stage_reg: Option<Res<'w, StageRegistryResource>>,
    assist_reg: Option<Res<'w, AssistRegistryResource>>,
    lan_rt: Option<Res<'w, LanSessionRuntime>>,
}

#[allow(clippy::too_many_arguments)]
fn handle_global_app_controls(
    state: Res<State<AppState>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut ctrl: ResMut<AppControlInput>,
    mut sim_buf: ResMut<BufferedMatchInput>,
    mut debug_cfg: ResMut<DebugOverlayConfig>,
    mut audio_cfg: ResMut<AudioConfigResource>,
    mut audio_dedup: ResMut<AudioEventDeduplicator>,
    mut runtime: Option<ResMut<MatchRuntimeState>>,
    mut dev_preview: Option<ResMut<DevClipPreviewState>>,
    mut series: ResMut<MatchSeriesState>,
    match_cfg: Option<Res<MatchConfig>>,
    regs: DevControlRegistries,
    mut event_log: ResMut<EventLogResource>,
    mut window: Single<&mut Window>,
) {
    let cur_state = *state.get();
    if ctrl.toggle_mute {
        ctrl.toggle_mute = false;
        audio_cfg.muted = !audio_cfg.muted;
    }
    if ctrl.volume_down {
        ctrl.volume_down = false;
        audio_cfg.adjust_master(-0.1);
    }
    if ctrl.volume_up {
        ctrl.volume_up = false;
        audio_cfg.adjust_master(0.1);
    }
    if ctrl.toggle_debug {
        ctrl.toggle_debug = false;
        debug_cfg.show_overlay = !debug_cfg.show_overlay;
    }
    if ctrl.toggle_collision {
        ctrl.toggle_collision = false;
        debug_cfg.show_collision = !debug_cfg.show_collision;
    }
    if ctrl.toggle_fullscreen {
        ctrl.toggle_fullscreen = false;
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            WindowMode::BorderlessFullscreen(_) => {
                WindowMode::Fullscreen(MonitorSelection::Current, VideoModeSelection::Current)
            }
            WindowMode::Fullscreen(_, _) => WindowMode::Windowed,
        };
    }

    if cur_state == AppState::InMatch && ctrl.toggle_pause && regs.lan_rt.is_none() {
        ctrl.toggle_pause = false;
        sim_buf.clear();
        next_state.set(AppState::Paused);
        return;
    } else {
        ctrl.toggle_pause = false;
    }

    if cur_state != AppState::InMatch || regs.lan_rt.is_some() {
        ctrl.exit_dev_clip_mode = false;
        ctrl.cycle_p2_mode = false;
        ctrl.reset_match = false;
        ctrl.debug_switch_p1_variant = false;
        ctrl.debug_switch_p2_variant = false;
        ctrl.debug_switch_stage = false;
        ctrl.debug_switch_p1_assist = false;
        ctrl.debug_grant_p1_qi = false;
        ctrl.prev_dev_clip = false;
        ctrl.next_dev_clip = false;
        ctrl.step_one_frame = false;
        return;
    }

    let Some(ref mut runtime) = runtime else {
        return;
    };

    if ctrl.exit_dev_clip_mode {
        ctrl.exit_dev_clip_mode = false;
        if let Some(ref mut dp) = dev_preview {
            dp.active = false;
        }
    }
    if ctrl.cycle_p2_mode {
        ctrl.cycle_p2_mode = false;
        if match_cfg
            .as_ref()
            .is_some_and(|c| c.mode == GameModeKind::Training)
        {
            sim_buf.p2_mode = sim_buf.p2_mode.cycle();
        }
    }
    let registry = regs.registry.as_ref();
    let stage_reg = regs.stage_reg.as_ref();
    let assist_reg = regs.assist_reg.as_ref();
    if ctrl.reset_match {
        ctrl.reset_match = false;
        if let (Some(cr), Some(sr), Some(ar)) = (registry, stage_reg, assist_reg) {
            let p1_i = runtime.sim.fighters[0].variant_index;
            let p2_i = runtime.sim.fighters[1].variant_index;
            let st_idx = sr.0.index_of(&runtime.sim.stage.stage_id).unwrap_or(0);
            let st_asset = sr.0.get(st_idx);
            let st_cfg = st_asset
                .map(|s| StageSimConfig::from_stage(&s.stage, &s.floors))
                .unwrap_or_else(StageSimConfig::default_sandbox);
            let a1 = runtime.sim.fighters[0].assist_index;
            let a2 = runtime.sim.fighters[1].assist_index;
            let mut next_sim = bvn_native::simulation::MatchSimState::new_match_configured(
                p1_i,
                p2_i,
                st_cfg,
                a1,
                a2,
                &cr.0.variants,
                &ar.0.assists,
            );
            if let Some(cfg) = match_cfg.as_ref() {
                next_sim.round_timer_secs = cfg.round_rules.round_time_secs;
            }
            next_sim.asset_fingerprint = runtime.sim.asset_fingerprint;
            runtime.sim = next_sim;
            runtime.paused = false;
            audio_dedup.clear();
            event_log.0.recent_events.clear();
            series.reset_for_new_match(runtime.sim.fighters[0].hp, runtime.sim.fighters[1].hp);
        }
    }
    if ctrl.debug_switch_p1_variant {
        ctrl.debug_switch_p1_variant = false;
        if let Some(cr) = registry.as_ref() {
            let len = cr.0.variants.len();
            if len > 0 {
                let next = (runtime.sim.fighters[0].variant_index + 1) % len;
                runtime.sim.fighters[0].variant_index = next;
                runtime.sim.fighters[0].anim.go_frame(0, false, true);
            }
        }
    }
    if ctrl.debug_switch_p2_variant {
        ctrl.debug_switch_p2_variant = false;
        if let Some(cr) = registry.as_ref() {
            let len = cr.0.variants.len();
            if len > 0 {
                let next = (runtime.sim.fighters[1].variant_index + 1) % len;
                runtime.sim.fighters[1].variant_index = next;
                runtime.sim.fighters[1].anim.go_frame(0, false, true);
            }
        }
    }
    if ctrl.debug_switch_stage {
        ctrl.debug_switch_stage = false;
        if let Some(sr) = stage_reg.as_ref() {
            let len = sr.0.stages.len();
            if len > 0 {
                let cur = sr.0.index_of(&runtime.sim.stage.stage_id).unwrap_or(0);
                let next = (cur + 1) % len;
                if let Some(st) = sr.0.get(next) {
                    runtime.sim.stage = StageSimConfig::from_stage(&st.stage, &st.floors);
                }
            }
        }
    }
    if ctrl.debug_switch_p1_assist {
        ctrl.debug_switch_p1_assist = false;
        if let Some(ar) = assist_reg.as_ref() {
            let len = ar.0.assists.len();
            if len > 0 {
                let next_a = runtime.sim.fighters[0]
                    .assist_index
                    .map(|i| (i + 1) % len)
                    .unwrap_or(0);
                runtime.sim.fighters[0].assist_index = Some(next_a);
                runtime.sim.fighters[0].assist_id = ar.0.get(next_a).map(|a| a.assist.id.clone());
                runtime.sim.fighters[0].fzqi_fp = runtime.sim.fighters[0].fzqi_max_fp;
            }
        }
    }
    if ctrl.debug_grant_p1_qi {
        ctrl.debug_grant_p1_qi = false;
        if match_cfg
            .as_ref()
            .is_some_and(|c| c.mode == GameModeKind::Training)
        {
            runtime.sim.fighters[0].add_qi(300);
            runtime.sim.fighters[0].fzqi_fp = runtime.sim.fighters[0].fzqi_max_fp;
        }
    }
    if ctrl.prev_dev_clip || ctrl.next_dev_clip {
        let go_prev = ctrl.prev_dev_clip;
        ctrl.prev_dev_clip = false;
        ctrl.next_dev_clip = false;
        if let (Some(cr), Some(ref mut dp)) = (registry.as_ref(), dev_preview.as_mut()) {
            let v_idx = runtime.sim.fighters[0].variant_index;
            if let Some(variant) = cr.0.get(v_idx) {
                let len = variant.animations.clips.len();
                if len > 0 {
                    if !dp.active {
                        dp.active = true;
                        dp.anim = runtime.sim.fighters[0].anim.clone();
                    }
                    let next_idx = if go_prev {
                        if dp.anim.clip_index == 0 {
                            len - 1
                        } else {
                            dp.anim.clip_index - 1
                        }
                    } else {
                        (dp.anim.clip_index + 1) % len
                    };
                    dp.anim.go_frame(next_idx, true, true);
                }
            }
        }
    }
    if ctrl.step_one_frame {
        ctrl.step_one_frame = false;
        if let (Some(cr), Some(ar)) = (registry.as_ref(), assist_reg.as_ref()) {
            runtime.paused = true;
            if dev_preview.as_ref().is_some_and(|dp| dp.active) {
                let v_idx = runtime.sim.fighters[0].variant_index;
                if let (Some(variant), Some(ref mut dp)) = (cr.0.get(v_idx), dev_preview.as_mut()) {
                    let _ = dp.anim.step_one_debug_frame(&variant.animations.clips);
                }
            } else {
                for _ in 0..2 {
                    let outs = runtime.sim.step_with_assists(
                        [FighterInput::default(), FighterInput::default()],
                        &cr.0.variants,
                        &ar.0.assists,
                    );
                    for out in &outs {
                        for key in event_log.0.dispatch(&out.triggered_events) {
                            warn!("Unsupported AnimationEvent encountered: {key}");
                        }
                    }
                }
            }
        }
    }
}
