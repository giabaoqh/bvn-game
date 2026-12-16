//! Debug HUD overlay (P1/P2 HP, Energy, Qi, Timer, State) and 2D collision/pivot gizmos.

use crate::animation::{
    swf_rect_center_offset, swf_sprite_center_offset, AnimationEventDispatcher,
};
use crate::assets::{RectI32, STAGE_HEIGHT};
use crate::audio::AudioConfigResource;
use crate::combat::{
    classify_skill_support, resolve_projectile_hit_rect, SkillSupportStatus, WorldRect,
};
use crate::input::BufferedMatchInput;
use crate::netcode::diagnostics::RollbackOverlayStats;
use crate::rendering::{
    AssistRenderRegistry, CharacterRenderRegistry, DevClipPreviewState, MatchRuntimeState,
};
use crate::simulation::{MatchPhase, SkillEntityKind, FP_SCALE};
use bevy::color::palettes::css::{AQUA, GOLD, LIME, MAGENTA, RED, WHITE, YELLOW};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;

#[derive(Component)]
pub struct DebugHudText;

#[derive(Resource, Default, Debug)]
pub struct DebugOverlayConfig {
    pub show_overlay: bool,
    pub show_collision: bool,
}

#[derive(Resource, Default, Debug)]
pub struct EventLogResource(pub AnimationEventDispatcher);

pub fn setup_debug_ui(mut commands: Commands) {
    commands.spawn((
        DebugHudText,
        Text::new("Loading BVN Native Online..."),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::srgb(0.92, 0.94, 0.98)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(8.0),
            left: Val::Px(8.0),
            padding: UiRect::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.06, 0.07, 0.1, 0.80)),
    ));
}

#[allow(clippy::too_many_arguments)]
pub fn update_debug_ui(
    config: Res<DebugOverlayConfig>,
    runtime: Option<Res<MatchRuntimeState>>,
    dev_preview: Option<Res<DevClipPreviewState>>,
    input_res: Res<BufferedMatchInput>,
    audio_cfg: Res<AudioConfigResource>,
    render_reg: Option<Res<CharacterRenderRegistry>>,
    event_log: Res<EventLogResource>,
    diagnostics: Res<DiagnosticsStore>,
    rollback_stats: Option<Res<RollbackOverlayStats>>,
    mut query: Query<(&mut Text, &mut Visibility), With<DebugHudText>>,
) {
    for (mut text, mut vis) in &mut query {
        let (Some(runtime), Some(dev_preview), Some(render_reg)) =
            (runtime.as_ref(), dev_preview.as_ref(), render_reg.as_ref())
        else {
            *vis = Visibility::Hidden;
            continue;
        };
        if !config.show_overlay {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Visible;

        let fps = diagnostics
            .get(&FrameTimeDiagnosticsPlugin::FPS)
            .and_then(|d| d.smoothed())
            .unwrap_or(0.0);

        let f0 = &runtime.sim.fighters[0];
        let f1 = &runtime.sim.fighters[1];
        let v0 = render_reg.registry.get(f0.variant_index);
        let v1 = render_reg.registry.get(f1.variant_index);

        let p1_anim = if dev_preview.active {
            &dev_preview.anim
        } else {
            &f0.anim
        };
        let v0_clips = v0.map(|v| v.active_clips(f0.active_stance_frame));
        let v1_clips = v1.map(|v| v.active_clips(f1.active_stance_frame));
        let p1_clip = v0_clips
            .and_then(|clips| clips.get(p1_anim.clip_index))
            .map(|c| ascii_clip_label(&c.label))
            .unwrap_or_else(|| "?".to_string());
        let p2_clip = v1_clips
            .and_then(|clips| clips.get(f1.anim.clip_index))
            .map(|c| ascii_clip_label(&c.label))
            .unwrap_or_else(|| "?".to_string());

        let p1_sf = v0_clips
            .and_then(|clips| p1_anim.current_source_frame(clips))
            .unwrap_or(1);
        let p2_sf = v1_clips
            .and_then(|clips| f1.anim.current_source_frame(clips))
            .unwrap_or(1);

        let phase_str = match runtime.sim.phase {
            MatchPhase::Fighting => format!("FIGHTING | Timer: {}s", runtime.sim.round_timer_secs),
            MatchPhase::RoundOver { winner: Some(w) } => {
                format!("ROUND OVER (P{} WINS! Press F5)", w + 1)
            }
            MatchPhase::RoundOver { winner: None } => "ROUND OVER (DRAW! Press F5)".to_string(),
        };
        let mode_str = if dev_preview.active {
            "DEV_CLIP_PREVIEW"
        } else {
            "2P_COMBAT_60HZ"
        };

        let p1_raw_label = v0_clips
            .and_then(|clips| clips.get(p1_anim.clip_index))
            .map(|c| c.label.as_str())
            .unwrap_or("站立");
        let p1_support = v0
            .map(
                |v| match classify_skill_support(&v.character.id, p1_raw_label) {
                    SkillSupportStatus::Supported => "Supported",
                    SkillSupportStatus::PartiallySupported(_) => "Partial",
                    SkillSupportStatus::Unsupported(_) => "Unsupported",
                    SkillSupportStatus::MissingAssets(_) => "MissingAssets",
                },
            )
            .unwrap_or("?");
        let proj_ids: Vec<String> = runtime
            .sim
            .projectiles
            .iter()
            .map(|p| format!("#{}({})", p.entity_id, p.projectile_id))
            .collect();
        let freeze_str = match runtime.sim.freeze_owner {
            Some(id) => format!("P{}", id + 1),
            None => "None".to_string(),
        };

        let f1_floor = f0
            .current_floor_idx
            .map(|i| format!("Floor#{i}"))
            .unwrap_or_else(|| {
                if f0.is_in_air {
                    "Air".to_string()
                } else {
                    "Bottom".to_string()
                }
            });
        let mut buffs = Vec::new();
        if f0.buff_attack_ticks_left > 0 {
            buffs.push(format!("ATK:+{}%", f0.buff_attack_bonus_pct));
        }
        if f0.buff_defense_ticks_left > 0 {
            buffs.push(format!("DEF:+{}%", f0.buff_defense_bonus_pct));
        }
        let buff_str = if buffs.is_empty() {
            String::new()
        } else {
            format!(" Buff:[{}]", buffs.join(","))
        };

        let rollback_line = if let Some(rb) = rollback_stats.as_ref().filter(|r| r.active) {
            let handle_str = rb
                .local_handle
                .map(|h| h.to_string())
                .unwrap_or_else(|| "N/A".to_string());
            let behind_l = rb
                .local_frames_behind
                .map(|v| v.to_string())
                .unwrap_or_else(|| "N/A".to_string());
            let behind_r = rb
                .remote_frames_behind
                .map(|v| v.to_string())
                .unwrap_or_else(|| "N/A".to_string());
            let send_q = rb
                .send_queue_len
                .map(|v| v.to_string())
                .unwrap_or_else(|| "N/A".to_string());
            format!(
                "\nRollback[{} | H={} | {}]: RTT={} | F={} Conf={} Pred={} | Delay={} Win={} | RBs={} Dist={}/{} | Behind=L:{}/R:{} SendQ={} | Sum@{}={} Desync={} | Step={}us Resim={}us",
                rb.mode_label,
                handle_str,
                rb.session_state,
                rb.ping_display,
                rb.current_frame,
                rb.confirmed_frame,
                rb.predicted_frames,
                rb.input_delay,
                rb.max_prediction_window,
                rb.rollback_count,
                rb.last_rollback_distance,
                rb.max_rollback_distance,
                behind_l,
                behind_r,
                send_q,
                rb.current_frame,
                rb.state_checksum_hex,
                rb.desync_count,
                rb.last_step_us,
                rb.last_resim_us,
            )
        } else {
            "\nRollback: Inactive (Local Mode) | Ping: N/A".to_string()
        };

        **text = format!(
            "BVN Native Online — Phase 5A ({mode_str}) | Stage(F8): {} | {phase_str}\n\
             FPS: {fps:.1} | Tick: {} | Hash: {:016x} | Freeze: {} | Paused: {} | P2(F4): {}\n\
             P1(F2)[{}]: HP {}/{} | EN {:.0}%{} | QI {}/{} | FZ {:.0}% ({}) | {:?} | {p1_clip} (f{p1_sf}, {p1_support}) | {f1_floor} | x={:.0}{buff_str}\n\
             P2(F7)[{}]: HP {}/{} | EN {:.0}%{} | QI {}/{} | FZ {:.0}% ({}) | {:?} | {p2_clip} (f{p2_sf}) | x={:.0}\n\
             Entities: Proj={} [{}] | Assists={} | Audio: Mute={} Vol={:.0}% Cues={} | Unsup: {}\n\
             P1: A/D W/K S(Down+K Drop) J/U I L O(Assist) J+K(Transform) | P2: Arrows+Num1-6\n\
             Dev: F1 HUD F2 P1 F7 P2 F8 Stage F9 Assist F4 P2AI F5 Reset F6 +300Qi | M -/+ Q/E P N C{rollback_line}",
            runtime.sim.stage.stage_id,
            runtime.sim.tick,
            runtime.sim.state_hash(),
            freeze_str,
            runtime.paused,
            input_res.p2_mode.label(),
            v0.map(|v| v.character.id.as_str()).unwrap_or("?"),
            f0.hp,
            f0.hp_max,
            f0.energy_fp as f32 / FP_SCALE as f32,
            if f0.energy_overload { "(OVL)" } else { "" },
            f0.qi,
            f0.qi_max,
            f0.fzqi_fp as f32 / FP_SCALE as f32,
            f0.assist_id.as_deref().unwrap_or("none"),
            f0.state,
            f0.x_fp as f32 / FP_SCALE as f32,
            v1.map(|v| v.character.id.as_str()).unwrap_or("?"),
            f1.hp,
            f1.hp_max,
            f1.energy_fp as f32 / FP_SCALE as f32,
            if f1.energy_overload { "(OVL)" } else { "" },
            f1.qi,
            f1.qi_max,
            f1.fzqi_fp as f32 / FP_SCALE as f32,
            f1.assist_id.as_deref().unwrap_or("none"),
            f1.state,
            f1.x_fp as f32 / FP_SCALE as f32,
            runtime.sim.projectiles.len(),
            proj_ids.join(","),
            runtime.sim.assists.len(),
            audio_cfg.muted,
            audio_cfg.master_volume * 100.0,
            audio_cfg.played_cues_total,
            event_log.0.unsupported_seen.len(),
        );
    }
}

pub fn draw_debug_gizmos(
    config: Res<DebugOverlayConfig>,
    runtime: Option<Res<MatchRuntimeState>>,
    dev_preview: Option<Res<DevClipPreviewState>>,
    render_reg: Option<Res<CharacterRenderRegistry>>,
    assist_reg: Option<Res<AssistRenderRegistry>>,
    mut gizmos: Gizmos,
) {
    if !config.show_overlay && !config.show_collision {
        return;
    }
    let (Some(runtime), Some(dev_preview)) = (runtime, dev_preview) else {
        return;
    };

    let st_left = runtime.sim.stage.left_fp as f32 / FP_SCALE as f32;
    let st_right = runtime.sim.stage.right_fp as f32 / FP_SCALE as f32;
    let st_w = (st_right - st_left).max(100.0);
    let bottom_px = runtime.sim.stage.player_bottom_fp as f32 / FP_SCALE as f32;
    let center_y = if bottom_px > 300.0 {
        -(bottom_px - 270.0)
    } else {
        0.0
    };
    gizmos.rect_2d(
        Isometry2d::from_translation(Vec2::new((st_left + st_right) * 0.5, center_y)),
        Vec2::new(st_w, STAGE_HEIGHT as f32),
        Color::srgba(0.35, 0.4, 0.5, 0.5),
    );
    let floor_y = -bottom_px;
    gizmos.line_2d(
        Vec2::new(st_left, floor_y),
        Vec2::new(st_right, floor_y),
        Color::srgba(0.45, 0.65, 0.95, 0.75),
    );
    for fl in &runtime.sim.stage.floors {
        let fy = -(fl.y_fp as f32 / FP_SCALE as f32);
        gizmos.line_2d(
            Vec2::new(fl.x_from_fp as f32 / FP_SCALE as f32, fy),
            Vec2::new(fl.x_to_fp as f32 / FP_SCALE as f32, fy),
            YELLOW,
        );
    }

    let Some(render_reg) = render_reg else {
        return;
    };

    for (idx, fighter) in runtime.sim.fighters.iter().enumerate() {
        let (px, py) = fighter.bevy_pos_pixels();
        gizmos.cross_2d(Vec2::new(px, py), 7.0, WHITE);

        let Some(variant) = render_reg.registry.get(fighter.variant_index) else {
            continue;
        };
        let active_anim = if idx == 0 && dev_preview.active {
            &dev_preview.anim
        } else {
            &fighter.anim
        };
        let stance_frame = if idx == 0 && dev_preview.active {
            0
        } else {
            fighter.active_stance_frame
        };
        let active_clips = variant.active_clips(stance_frame);
        let source_frame = active_anim.current_source_frame(active_clips).unwrap_or(1);

        if let Some(fe) = variant
            .active_atlas(stance_frame)
            .frames
            .get(&source_frame.to_string())
        {
            if !fe.empty {
                let (cx, cy) = swf_sprite_center_offset(fe, fighter.facing_right);
                gizmos.rect_2d(
                    Isometry2d::from_translation(Vec2::new(px + cx, py + cy)),
                    Vec2::new(fe.w as f32, fe.h as f32),
                    GOLD,
                );
            }
        }

        if !config.show_collision {
            continue;
        }
        if let Some(col) = variant
            .active_collision(stance_frame)
            .frames
            .get(&source_frame.to_string())
        {
            for r in &col.hurtboxes {
                let (cx, cy) = swf_rect_center_offset(r, fighter.facing_right);
                gizmos.rect_2d(
                    Isometry2d::from_translation(Vec2::new(px + cx, py + cy)),
                    Vec2::new(r.w as f32, r.h as f32),
                    LIME,
                );
            }
            for r in &col.hitboxes {
                let rect = crate::assets::RectI32 {
                    x: r.x,
                    y: r.y,
                    w: r.w,
                    h: r.h,
                };
                let (cx, cy) = swf_rect_center_offset(&rect, fighter.facing_right);
                gizmos.rect_2d(
                    Isometry2d::from_translation(Vec2::new(px + cx, py + cy)),
                    Vec2::new(r.w as f32, r.h as f32),
                    RED,
                );
            }
            for r in &col.ai_sensors {
                let (cx, cy) = swf_rect_center_offset(r, fighter.facing_right);
                gizmos.rect_2d(
                    Isometry2d::from_translation(Vec2::new(px + cx, py + cy)),
                    Vec2::new(r.w as f32, r.h as f32),
                    AQUA,
                );
            }
        }
    }

    if config.show_collision {
        for proj in &runtime.sim.projectiles {
            if proj.kind == SkillEntityKind::Projectile {
                let rect = resolve_projectile_hit_rect(
                    &proj.local_hit_area,
                    proj.x_fp,
                    proj.y_fp,
                    proj.facing_right,
                    proj.scale_x_fp,
                    proj.scale_y_fp,
                );
                let w = rect.w_fp as f32 / FP_SCALE as f32;
                let h = rect.h_fp as f32 / FP_SCALE as f32;
                let cx = rect.x_fp as f32 / FP_SCALE as f32 + w * 0.5;
                let cy = -(rect.y_fp as f32 / FP_SCALE as f32 + h * 0.5);
                gizmos.rect_2d(
                    Isometry2d::from_translation(Vec2::new(cx, cy)),
                    Vec2::new(w, h),
                    MAGENTA,
                );
            } else if let Some(variant) = render_reg.registry.get(proj.owner_variant_index) {
                if let Some(att_def) = variant
                    .active_projectiles(proj.owner_stance_frame)
                    .attacker(&proj.projectile_id, proj.sprite_id)
                {
                    if let Some(hbs) = att_def.hitboxes_by_frame.get(&proj.anim_frame.to_string()) {
                        for hb in hbs {
                            let wr = WorldRect::from_swf_rect(
                                &RectI32 {
                                    x: hb.x,
                                    y: hb.y,
                                    w: hb.w,
                                    h: hb.h,
                                },
                                proj.x_fp,
                                proj.y_fp,
                                proj.facing_right,
                            );
                            let w = wr.w_fp as f32 / FP_SCALE as f32;
                            let h = wr.h_fp as f32 / FP_SCALE as f32;
                            let cx = wr.x_fp as f32 / FP_SCALE as f32 + w * 0.5;
                            let cy = -(wr.y_fp as f32 / FP_SCALE as f32 + h * 0.5);
                            gizmos.rect_2d(
                                Isometry2d::from_translation(Vec2::new(cx, cy)),
                                Vec2::new(w, h),
                                MAGENTA,
                            );
                        }
                    }
                }
            }
        }
        if let Some(ar) = assist_reg {
            for assist in &runtime.sim.assists {
                if let Some(a_assets) = ar.registry.get(assist.assist_index) {
                    if let Some(hbs) = a_assets
                        .assist
                        .hitboxes_by_frame
                        .get(&assist.anim_frame.to_string())
                    {
                        for hb in hbs {
                            let wr = WorldRect::from_swf_rect(
                                &RectI32 {
                                    x: hb.x,
                                    y: hb.y,
                                    w: hb.w,
                                    h: hb.h,
                                },
                                assist.x_fp,
                                assist.y_fp,
                                assist.facing_right,
                            );
                            let w = wr.w_fp as f32 / FP_SCALE as f32;
                            let h = wr.h_fp as f32 / FP_SCALE as f32;
                            let cx = wr.x_fp as f32 / FP_SCALE as f32 + w * 0.5;
                            let cy = -(wr.y_fp as f32 / FP_SCALE as f32 + h * 0.5);
                            gizmos.rect_2d(
                                Isometry2d::from_translation(Vec2::new(cx, cy)),
                                Vec2::new(w, h),
                                RED,
                            );
                        }
                    }
                }
            }
        }
    }
}

fn ascii_clip_label(label: &str) -> String {
    let mapped = match label {
        "站立" => "idle",
        "走" => "walk",
        "瞬步" => "dash",
        "起跳" => "jump_start",
        "跳" => "jump",
        "跳中" => "jump_mid",
        "落" => "fall",
        "落地" => "land",
        "跳砍" => "air_attack",
        "跳招" => "air_skill",
        "跳招loop" => "air_skill_loop",
        "跳招2" => "air_skill_2",
        "跳招3" => "air_skill_3",
        "砍1" => "attack_1",
        "砍2" => "attack_2",
        "砍3" => "attack_3",
        "砍技1" => "combo_1",
        "砍技2" => "combo_2",
        "砍技2x" => "combo_2x",
        "招1" => "skill_1",
        "招12" => "skill_12",
        "招12x" => "skill_12x",
        "招13" => "skill_13",
        "招2" => "skill_2",
        "招21" => "skill_21",
        "招3" => "skill_3",
        "摔1" => "throw_1",
        "摔2" => "throw_2",
        "必杀" => "bisha",
        "上必杀" => "bisha_up",
        "超必杀" => "bisha_super",
        "防御" => "guard",
        "防御恢复" => "guard_recover",
        "被打" => "hurt",
        "击飞" => "knockback",
        "击飞_落" => "knockback_fall",
        "击飞_弹" => "knockback_bounce",
        "击飞_倒" => "knockback_down",
        "击飞_起" => "knockback_rise",
        "起身" => "wakeup",
        "开场" => "intro",
        "胜利" => "win",
        "失败" => "lose",
        "万解" => "bankai",
        "万解S" => "bankai_s",
        _ => {
            if label.is_ascii() {
                return label.to_string();
            }
            return format!(
                "clip_u{:x}",
                label.chars().next().map(|c| c as u32).unwrap_or(0)
            );
        }
    };
    mapped.to_string()
}
