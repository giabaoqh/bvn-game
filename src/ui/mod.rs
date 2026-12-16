//! Native UI textures, Battle HUD (mirroring BVN 3.5 `FightUI` / `FightBar` / `QiBar` / `HitsUI`),
//! and shared menu components.

pub mod components;
pub mod internet;
pub mod menus;
pub mod multiplayer;
pub mod navigation;
pub mod theme;

use crate::app_state::{AppState, AssetCatalogResource, MatchSeriesState};
use crate::asset_root::AssetRoot;
use crate::config::GameModeKind;
use crate::netcode::lan_gui::LanSessionRuntime;
use crate::rendering::{AssistRegistryResource, CharacterRegistryResource, MatchRuntimeState};
use crate::simulation::FP_SCALE;
use crate::ui::theme::{format_network_quality_summary, ACCENT_BORDER_BLUE, BG_PANEL};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Map SWF UTF-8 CJK bundle names to clean ASCII/Romanized labels when the bundled font lacks CJK glyphs.
pub fn sanitize_ui_name(id: &str, raw_name: &str) -> String {
    if raw_name.is_ascii() && !raw_name.trim().is_empty() {
        return raw_name.to_string();
    }
    match id {
        "ichigo" => "Ichigo Kurosaki".into(),
        "ichigo_bankai" => "Ichigo (Bankai)".into(),
        "ichigo_vizored" => "Ichigo (Vizored)".into(),
        "ikkaku" => "Ikkaku Madarame".into(),
        "naruto" => "Naruto Uzumaki".into(),
        "naruto_oneTail" => "Naruto (One-Tail)".into(),
        "naruto_fourTail" => "Naruto (Four-Tail)".into(),
        "chad" => "Yasutora Sado (Chad)".into(),
        "deidara" => "Deidara".into(),
        "deidara_old" => "Deidara (Legacy)".into(),
        "grimmjow" => "Grimmjow Jaegerjaquez".into(),
        "killerbee" => "Killer Bee".into(),
        "naruto_hermit" => "Naruto (Sage Mode)".into(),
        "naruto_kurama" => "Naruto (Kurama)".into(),
        "orochimaru" => "Orochimaru".into(),
        "renji" => "Renji Abarai".into(),
        "rukia" => "Rukia Kuchiki".into(),
        "rukia_shikai" => "Rukia (Shikai)".into(),
        "toushirou" => "Toushirou Hitsugaya".into(),
        "toushirou_bankai" => "Toushirou (Bankai)".into(),
        "ogihci" => "Ogihci (Hollow Ichigo)".into(),
        "ogihci_bankai" => "Ogihci (Bankai)".into(),
        "ulquiorra" => "Ulquiorra Cifer".into(),
        "ulquiorra_resurreccion" => "Ulquiorra (Resurreccion)".into(),
        "kenshin" => "Kenshin Himura".into(),
        "kenshin_slash" => "Kenshin (Battousai)".into(),
        "sasuke" => "Sasuke Uchiha".into(),
        "sasuke_mantra" => "Sasuke (Curse Mark)".into(),
        "sasuke_susanoo_old" => "Sasuke (Susanoo Legacy)".into(),
        "gin" => "Gin Ichimaru".into(),
        "kimimaro" => "Kimimaro".into(),
        "konan" => "Konan".into(),
        "lee_domen" => "Rock Lee (Hidden Lotus)".into(),
        "madara" => "Madara Uchiha".into(),
        "neji" => "Neji Hyuga".into(),
        "pain" => "Pain (Six Paths)".into(),
        "pain_old" => "Pain (Legacy)".into(),
        "sakura" => "Sakura Haruno".into(),
        "byakuya" => "Byakuya Kuchiki".into(),
        "byakuya_bankai" => "Byakuya (Bankai)".into(),
        "ichigo_vizored_half" => "Ichigo (Half-Hollow)".into(),
        "ichigo_zero" => "Ichigo (Zero)".into(),
        "obito" => "Obito Uchiha".into(),
        "obito_trueColors" => "Obito (True Colors)".into(),
        "aizen" => "Sosuke Aizen".into(),
        "itachi_old" => "Itachi (Legacy)".into(),
        "kenpachi" => "Kenpachi Zaraki".into(),
        "lee" => "Rock Lee".into(),
        "orihime" => "Orihime Inoue".into(),
        "kon" => "Kon".into(),
        "uryuu" => "Uryuu Ishida".into(),
        "random" => "Random Stage".into(),
        "xianshi" => "Karakura Town (Xianshi)".into(),
        "liuhunjie" => "Rukongai (Liuhunjie)".into(),
        "jingyantin" => "Seireitei Shrine (Jingyantin)".into(),
        "shuangji" => "Soukyoku Hill (Shuangji)".into(),
        "shihunjietongdao" => "Dangai Passage".into(),
        "jianchang" => "Sword Field (Jianchang)".into(),
        "zoulang" => "13th Division Corridor".into(),
        "neixin" => "Inner World (Ichigo)".into(),
        "muyecun" => "Konoha Village (Muyecun)".into(),
        "wenquan" => "Hot Springs (Wenquan)".into(),
        "pubu" => "Valley of the End Waterfall".into(),
        "louding" => "Academy Rooftop (Louding)".into(),
        "yuzhibocun" => "Uchiha District (Yuzhibocun)".into(),
        "senlin" => "Forest of Death (Senlin)".into(),
        "wuyingcun" => "Hidden Mist (Wuyingcun)".into(),
        "desert" => "Desert (Hueco Mundo)".into(),
        "mountain" => "Rocky Mountain".into(),
        "snow" => "Land of Iron Snowfield".into(),
        "woods" => "Forest Clearing (Woods)".into(),
        _ => id.replace('_', " ").to_uppercase(),
    }
}

/// Loaded authentic SWF UI textures + portrait/thumbnail cache (menus load portraits lazily).
#[derive(Resource, Default, Clone)]
pub struct UiAssetsResource {
    pub textures: HashMap<String, Handle<Image>>,
    pub portraits: HashMap<String, Handle<Image>>,
    pub asset_root: Option<PathBuf>,
}

impl UiAssetsResource {
    pub fn load_from_catalog(catalog: &AssetCatalogResource, asset_server: &AssetServer) -> Self {
        Self::load_from_catalog_at(catalog, asset_server, None)
    }

    pub fn load_from_catalog_at(
        catalog: &AssetCatalogResource,
        asset_server: &AssetServer,
        asset_root: Option<&AssetRoot>,
    ) -> Self {
        let mut res = Self {
            asset_root: asset_root.map(|r| r.root.clone()),
            ..Default::default()
        };
        if let Some(m) = &catalog.ui_manifest {
            for (k, info) in &m.textures {
                let fs_path = res
                    .asset_root
                    .as_ref()
                    .map(|r| r.join(&info.path))
                    .unwrap_or_else(|| PathBuf::from(&info.path));
                if fs_path.is_file() {
                    let rel = asset_root
                        .map(|r| r.to_bevy_rel_path(Path::new(&info.path)))
                        .unwrap_or_else(|| info.path.clone());
                    res.textures.insert(k.clone(), asset_server.load(rel));
                }
            }
        }
        res
    }

    pub fn get_texture(&self, key: &str) -> Option<Handle<Image>> {
        self.textures.get(key).cloned()
    }

    pub fn get_or_load_image(
        &mut self,
        rel_path: &str,
        asset_server: &AssetServer,
    ) -> Option<Handle<Image>> {
        if let Some(h) = self.portraits.get(rel_path) {
            return Some(h.clone());
        }
        let fs_path = self
            .asset_root
            .as_ref()
            .map(|r| r.join(rel_path))
            .unwrap_or_else(|| PathBuf::from(rel_path));
        if fs_path.is_file() {
            let asset_rel = if let Some(ref root) = self.asset_root {
                Path::new(rel_path)
                    .strip_prefix(root)
                    .unwrap_or_else(|_| Path::new(rel_path))
                    .to_string_lossy()
                    .replace('\\', "/")
            } else {
                rel_path.replace('\\', "/")
            };
            let h: Handle<Image> = asset_server.load(asset_rel);
            self.portraits.insert(rel_path.to_string(), h.clone());
            return Some(h);
        }
        None
    }
}

// ---------- Original Battle HUD (`FightUI` / `FightBar` / `QiBar` / `HitsUI`) ----------

#[derive(Component)]
pub struct BattleHudRoot;

#[derive(Component)]
pub struct HudHpFill(pub usize);

#[derive(Component)]
pub struct HudHpTrail(pub usize);

#[derive(Component)]
pub struct HudEnergyFill(pub usize);

#[derive(Component)]
pub struct HudQiFill(pub usize);

#[derive(Component)]
pub struct HudAssistFill(pub usize);

#[derive(Component)]
pub struct HudTimerText;

#[derive(Component)]
pub struct HudNameText(pub usize);

#[derive(Component)]
pub struct HudVariantBadge(pub usize);

#[derive(Component)]
pub struct HudWinPip {
    pub player: usize,
    pub pip_idx: u8,
}

#[derive(Component)]
pub struct HudComboText(pub usize);

#[derive(Component)]
pub struct HudPortraitImg(pub usize);

#[derive(Component)]
pub struct HudAssistPortraitImg(pub usize);

#[derive(Component)]
pub struct HudQiValueText(pub usize);

#[derive(Component)]
pub struct HudAssistStatusText(pub usize);

#[derive(Component)]
pub struct HudNetQualityBox;

#[derive(Component)]
pub struct HudNetQualityText;

#[derive(Resource, Default)]
pub struct HudVisualState {
    pub trail_ratio: [f32; 2],
    pub last_portrait_id: [String; 2],
}

pub fn spawn_battle_hud(
    mut commands: Commands,
    mut ui_assets: ResMut<UiAssetsResource>,
    asset_server: Res<AssetServer>,
    runtime: Option<Res<MatchRuntimeState>>,
    char_reg: Option<Res<CharacterRegistryResource>>,
    assist_reg: Option<Res<AssistRegistryResource>>,
    existing: Query<Entity, With<BattleHudRoot>>,
) {
    if !existing.is_empty() {
        return;
    }
    let Some(runtime) = runtime else {
        return;
    };
    let mut portrait_handles: [Option<Handle<Image>>; 2] = [None, None];
    let mut assist_portrait_handles: [Option<Handle<Image>>; 2] = [None, None];
    let mut names = ["PLAYER 1".to_string(), "PLAYER 2".to_string()];
    for slot in 0..2 {
        let v_idx = runtime.sim.fighters[slot].variant_index;
        if let Some(v) = char_reg.as_ref().and_then(|r| r.0.get(v_idx)) {
            names[slot] = format!(
                "{} [{}]",
                sanitize_ui_name(&v.character.id, &v.character.name),
                v.character.id
            );
            if let Some(p) = &v.character.portrait_path {
                portrait_handles[slot] = ui_assets.get_or_load_image(p, &asset_server);
            }
        }
        if let Some(a_idx) = runtime.sim.fighters[slot].assist_index {
            if let Some(a) = assist_reg.as_ref().and_then(|r| r.0.get(a_idx)) {
                if let Some(p) = &a.assist.portrait_path {
                    assist_portrait_handles[slot] = ui_assets.get_or_load_image(p, &asset_server);
                }
            }
        }
    }

    commands.insert_resource(HudVisualState {
        trail_ratio: [1.0, 1.0],
        last_portrait_id: Default::default(),
    });

    let hp_green_tex = ui_assets.get_texture("hud_hp_fill_green");
    let hp_red_tex = ui_assets.get_texture("hud_hp_fill_red");

    commands
        .spawn((
            BattleHudRoot,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(0.0),
                left: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(12.0)),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            // Top bar: P1 panel | Timer | P2 panel
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::FlexStart,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|top| {
                // P1 Left Panel
                spawn_player_top_hud(
                    top,
                    0,
                    &names[0],
                    portrait_handles[0].clone(),
                    hp_green_tex.clone(),
                    hp_red_tex.clone(),
                );

                // Center Round Timer + Compact Network Quality Indicator (when Online)
                top.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|center_col| {
                    center_col
                        .spawn((
                            Node {
                                width: Val::Px(98.0),
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.05, 0.07, 0.14, 0.85)),
                            BorderColor::all(Color::srgb(0.90, 0.72, 0.25)),
                        ))
                        .with_children(|center| {
                            center.spawn((
                                HudTimerText,
                                Text::new("60"),
                                TextFont {
                                    font_size: FontSize::Px(26.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(1.0, 0.92, 0.45)),
                            ));
                        });
                    center_col
                        .spawn((
                            HudNetQualityBox,
                            Node {
                                display: Display::None,
                                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                ..default()
                            },
                            BackgroundColor(BG_PANEL),
                            BorderColor::all(ACCENT_BORDER_BLUE),
                        ))
                        .with_children(|nq| {
                            nq.spawn((
                                HudNetQualityText,
                                Text::new(""),
                                TextFont {
                                    font_size: FontSize::Px(10.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.84, 0.92, 1.0)),
                            ));
                        });
                });

                // P2 Right Panel
                spawn_player_top_hud(
                    top,
                    1,
                    &names[1],
                    portrait_handles[1].clone(),
                    hp_green_tex.clone(),
                    hp_red_tex.clone(),
                );
            });

            // Bottom bar: Qi (3 super bars) + Assist Gauge (`fzqi1`, `fzqi2`)
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::FlexEnd,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|bot| {
                spawn_player_bottom_hud(bot, 0, assist_portrait_handles[0].clone());
                spawn_player_bottom_hud(bot, 1, assist_portrait_handles[1].clone());
            });
        });
}

fn spawn_player_top_hud(
    parent: &mut ChildSpawnerCommands,
    slot: usize,
    name: &str,
    portrait: Option<Handle<Image>>,
    hp_green: Option<Handle<Image>>,
    hp_red: Option<Handle<Image>>,
) {
    let is_right = slot == 1;
    let align = if is_right {
        AlignItems::FlexEnd
    } else {
        AlignItems::FlexStart
    };
    let row_dir = if is_right {
        FlexDirection::RowReverse
    } else {
        FlexDirection::Row
    };

    parent
        .spawn(Node {
            width: Val::Percent(40.0),
            flex_direction: row_dir,
            align_items: AlignItems::FlexStart,
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|panel| {
            // Portrait frame
            panel
                .spawn((
                    Node {
                        width: Val::Px(58.0),
                        height: Val::Px(54.0),
                        border: UiRect::all(Val::Px(2.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.08, 0.12, 0.22, 0.9)),
                    BorderColor::all(if slot == 0 {
                        Color::srgb(0.25, 0.72, 1.0)
                    } else {
                        Color::srgb(1.0, 0.35, 0.35)
                    }),
                ))
                .with_children(|frame| {
                    let img = portrait.unwrap_or_default();
                    frame.spawn((
                        HudPortraitImg(slot),
                        ImageNode::new(img),
                        Node {
                            width: Val::Px(52.0),
                            height: Val::Px(48.0),
                            ..default()
                        },
                    ));
                });

            // Bars + Name + Win Pips + Combo
            panel
                .spawn(Node {
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    align_items: align,
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|col| {
                    // Name & transform badge
                    col.spawn(Node {
                        flex_direction: row_dir,
                        column_gap: Val::Px(8.0),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|hdr| {
                        hdr.spawn((
                            HudNameText(slot),
                            Text::new(name),
                            TextFont {
                                font_size: FontSize::Px(13.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.95, 0.96, 0.99)),
                        ));
                        hdr.spawn((
                            HudVariantBadge(slot),
                            Text::new(""),
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.80, 0.28)),
                        ));
                    });

                    // HP Bar (`270x18`)
                    col.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Px(18.0),
                            border: UiRect::all(Val::Px(2.0)),
                            justify_content: if is_right {
                                JustifyContent::FlexEnd
                            } else {
                                JustifyContent::FlexStart
                            },
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.10, 0.11, 0.15, 0.92)),
                        BorderColor::all(Color::srgb(0.42, 0.82, 0.96)),
                    ))
                    .with_children(|bar| {
                        if let Some(red) = hp_red {
                            bar.spawn((
                                HudHpTrail(slot),
                                ImageNode::new(red),
                                Node {
                                    position_type: PositionType::Absolute,
                                    top: Val::Px(0.0),
                                    bottom: Val::Px(0.0),
                                    left: if is_right { Val::Auto } else { Val::Px(0.0) },
                                    right: if is_right { Val::Px(0.0) } else { Val::Auto },
                                    width: Val::Percent(100.0),
                                    ..default()
                                },
                            ));
                        } else {
                            bar.spawn((
                                HudHpTrail(slot),
                                Node {
                                    position_type: PositionType::Absolute,
                                    top: Val::Px(0.0),
                                    bottom: Val::Px(0.0),
                                    left: if is_right { Val::Auto } else { Val::Px(0.0) },
                                    right: if is_right { Val::Px(0.0) } else { Val::Auto },
                                    width: Val::Percent(100.0),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.88, 0.22, 0.12)),
                            ));
                        }

                        if let Some(green) = hp_green {
                            bar.spawn((
                                HudHpFill(slot),
                                ImageNode::new(green),
                                Node {
                                    width: Val::Percent(100.0),
                                    height: Val::Percent(100.0),
                                    ..default()
                                },
                            ));
                        } else {
                            bar.spawn((
                                HudHpFill(slot),
                                Node {
                                    width: Val::Percent(100.0),
                                    height: Val::Percent(100.0),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.22, 0.84, 0.25)),
                            ));
                        }
                    });

                    // Energy Bar (`8px`)
                    col.spawn((
                        Node {
                            width: Val::Percent(82.0),
                            height: Val::Px(8.0),
                            border: UiRect::all(Val::Px(1.0)),
                            justify_content: if is_right {
                                JustifyContent::FlexEnd
                            } else {
                                JustifyContent::FlexStart
                            },
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.08, 0.10, 0.14, 0.90)),
                        BorderColor::all(Color::srgb(0.35, 0.45, 0.65)),
                    ))
                    .with_children(|eb| {
                        eb.spawn((
                            HudEnergyFill(slot),
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.20, 0.78, 0.96)),
                        ));
                    });

                    // Win pips + combo badge
                    col.spawn(Node {
                        flex_direction: row_dir,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        ..default()
                    })
                    .with_children(|meta| {
                        for pip in 0..2_u8 {
                            meta.spawn((
                                HudWinPip {
                                    player: slot,
                                    pip_idx: pip,
                                },
                                Node {
                                    width: Val::Px(14.0),
                                    height: Val::Px(14.0),
                                    border: UiRect::all(Val::Px(1.5)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.15, 0.16, 0.22, 0.85)),
                                BorderColor::all(Color::srgb(0.85, 0.75, 0.35)),
                            ));
                        }
                        meta.spawn((
                            HudComboText(slot),
                            Text::new(""),
                            TextFont {
                                font_size: FontSize::Px(15.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.68, 0.18)),
                        ));
                    });
                });
        });
}

fn spawn_player_bottom_hud(
    parent: &mut ChildSpawnerCommands,
    slot: usize,
    assist_portrait: Option<Handle<Image>>,
) {
    let is_right = slot == 1;
    let row_dir = if is_right {
        FlexDirection::RowReverse
    } else {
        FlexDirection::Row
    };

    parent
        .spawn((
            Node {
                width: Val::Px(260.0),
                flex_direction: row_dir,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                padding: UiRect::all(Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.07, 0.12, 0.80)),
            BorderColor::all(Color::srgb(0.32, 0.42, 0.62)),
        ))
        .with_children(|panel| {
            // Assist portrait
            panel
                .spawn((
                    Node {
                        width: Val::Px(38.0),
                        height: Val::Px(38.0),
                        border: UiRect::all(Val::Px(1.5)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.10, 0.12, 0.18, 0.9)),
                    BorderColor::all(Color::srgb(0.90, 0.70, 0.30)),
                ))
                .with_children(|f| {
                    f.spawn((
                        HudAssistPortraitImg(slot),
                        ImageNode::new(assist_portrait.unwrap_or_default()),
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Percent(100.0),
                            ..default()
                        },
                    ));
                });

            // Qi + Assist bars
            panel
                .spawn(Node {
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|bars| {
                    bars.spawn(Node {
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    })
                    .with_children(|lbls| {
                        lbls.spawn((
                            HudQiValueText(slot),
                            Text::new("QI Lv.0 (0)"),
                            TextFont {
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.45, 0.88, 1.0)),
                        ));
                        lbls.spawn((
                            HudAssistStatusText(slot),
                            Text::new("FZ: READY"),
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.85, 0.35)),
                        ));
                    });

                    // Qi bar (0..300)
                    bars.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Px(10.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.12, 0.14, 0.20, 0.95)),
                    ))
                    .with_children(|qbar| {
                        qbar.spawn((
                            HudQiFill(slot),
                            Node {
                                width: Val::Percent(0.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.24, 0.65, 1.0)),
                        ));
                    });

                    // Assist gauge (`0..100`)
                    bars.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Px(6.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.12, 0.14, 0.20, 0.95)),
                    ))
                    .with_children(|fbar| {
                        fbar.spawn((
                            HudAssistFill(slot),
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.98, 0.78, 0.22)),
                        ));
                    });
                });
        });
}

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct BattleHudQueries<'w, 's> {
    pub hp_fills: Query<
        'w,
        's,
        (&'static HudHpFill, &'static mut Node),
        (
            Without<HudHpTrail>,
            Without<HudEnergyFill>,
            Without<HudQiFill>,
            Without<HudAssistFill>,
        ),
    >,
    pub hp_trails: Query<
        'w,
        's,
        (&'static HudHpTrail, &'static mut Node),
        (
            Without<HudHpFill>,
            Without<HudEnergyFill>,
            Without<HudQiFill>,
            Without<HudAssistFill>,
        ),
    >,
    pub en_fills: Query<
        'w,
        's,
        (
            &'static HudEnergyFill,
            &'static mut Node,
            &'static mut BackgroundColor,
        ),
        (
            Without<HudHpFill>,
            Without<HudHpTrail>,
            Without<HudQiFill>,
            Without<HudAssistFill>,
        ),
    >,
    pub qi_fills: Query<
        'w,
        's,
        (
            &'static HudQiFill,
            &'static mut Node,
            &'static mut BackgroundColor,
        ),
        (
            Without<HudHpFill>,
            Without<HudHpTrail>,
            Without<HudEnergyFill>,
            Without<HudAssistFill>,
        ),
    >,
    pub fz_fills: Query<
        'w,
        's,
        (&'static HudAssistFill, &'static mut Node),
        (
            Without<HudHpFill>,
            Without<HudHpTrail>,
            Without<HudEnergyFill>,
            Without<HudQiFill>,
        ),
    >,
    pub timer_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<HudTimerText>,
            Without<HudNameText>,
            Without<HudVariantBadge>,
            Without<HudComboText>,
            Without<HudQiValueText>,
            Without<HudAssistStatusText>,
        ),
    >,
    pub name_q: Query<
        'w,
        's,
        (&'static HudNameText, &'static mut Text),
        (
            Without<HudTimerText>,
            Without<HudVariantBadge>,
            Without<HudComboText>,
            Without<HudQiValueText>,
            Without<HudAssistStatusText>,
        ),
    >,
    pub badge_q: Query<
        'w,
        's,
        (&'static HudVariantBadge, &'static mut Text),
        (
            Without<HudTimerText>,
            Without<HudNameText>,
            Without<HudComboText>,
            Without<HudQiValueText>,
            Without<HudAssistStatusText>,
        ),
    >,
    pub combo_q: Query<
        'w,
        's,
        (&'static HudComboText, &'static mut Text),
        (
            Without<HudTimerText>,
            Without<HudNameText>,
            Without<HudVariantBadge>,
            Without<HudQiValueText>,
            Without<HudAssistStatusText>,
        ),
    >,
    pub qi_txt_q: Query<
        'w,
        's,
        (&'static HudQiValueText, &'static mut Text),
        (
            Without<HudTimerText>,
            Without<HudNameText>,
            Without<HudVariantBadge>,
            Without<HudComboText>,
            Without<HudAssistStatusText>,
        ),
    >,
    pub fz_txt_q: Query<
        'w,
        's,
        (&'static HudAssistStatusText, &'static mut Text),
        (
            Without<HudTimerText>,
            Without<HudNameText>,
            Without<HudVariantBadge>,
            Without<HudComboText>,
            Without<HudQiValueText>,
        ),
    >,
    pub portrait_q: Query<'w, 's, (&'static HudPortraitImg, &'static mut ImageNode)>,
    pub pip_q: Query<
        'w,
        's,
        (&'static HudWinPip, &'static mut BackgroundColor),
        (Without<HudEnergyFill>, Without<HudQiFill>),
    >,
    pub net_box_q: Query<
        'w,
        's,
        (&'static mut Node, &'static mut BorderColor),
        (
            With<HudNetQualityBox>,
            Without<HudHpFill>,
            Without<HudHpTrail>,
            Without<HudEnergyFill>,
            Without<HudQiFill>,
            Without<HudAssistFill>,
        ),
    >,
    pub net_txt_q: Query<
        'w,
        's,
        (&'static mut Text, &'static mut TextColor),
        (
            With<HudNetQualityText>,
            Without<HudTimerText>,
            Without<HudNameText>,
            Without<HudVariantBadge>,
            Without<HudComboText>,
            Without<HudQiValueText>,
            Without<HudAssistStatusText>,
        ),
    >,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_battle_hud(
    time: Res<Time>,
    mut ui_assets: ResMut<UiAssetsResource>,
    asset_server: Res<AssetServer>,
    mut hud_vis: Option<ResMut<HudVisualState>>,
    runtime: Option<Res<MatchRuntimeState>>,
    series: Option<Res<MatchSeriesState>>,
    char_reg: Option<Res<CharacterRegistryResource>>,
    cfg: Option<Res<crate::config::MatchConfig>>,
    lan_rt: Option<Res<LanSessionRuntime>>,
    mut queries: BattleHudQueries,
) {
    let Some(runtime) = runtime else {
        return;
    };
    let dt = time.delta_secs();
    let wins_needed = cfg.as_ref().map(|c| c.round_rules.wins_to_win).unwrap_or(2);
    let is_training = cfg
        .as_ref()
        .is_some_and(|c| c.mode == GameModeKind::Training);

    // Trail decay (pure presentation!)
    let mut hp_ratios = [1.0_f32; 2];
    for slot in 0..2 {
        let f = &runtime.sim.fighters[slot];
        hp_ratios[slot] = if f.hp_max > 0 {
            (f.hp.max(0) as f32 / f.hp_max as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    if let Some(ref mut vis) = hud_vis {
        for slot in 0..2 {
            if vis.trail_ratio[slot] < hp_ratios[slot] {
                vis.trail_ratio[slot] = hp_ratios[slot];
            } else {
                vis.trail_ratio[slot] = (vis.trail_ratio[slot] - dt * 0.45).max(hp_ratios[slot]);
            }
        }
    }

    for (m, mut node) in &mut queries.hp_fills {
        node.width = Val::Percent(hp_ratios[m.0] * 100.0);
    }
    if let Some(ref vis) = hud_vis {
        for (m, mut node) in &mut queries.hp_trails {
            node.width = Val::Percent(vis.trail_ratio[m.0] * 100.0);
        }
    }
    for (m, mut node, mut bg) in &mut queries.en_fills {
        let f = &runtime.sim.fighters[m.0];
        let r = if f.energy_max_fp > 0 {
            (f.energy_fp.max(0) as f32 / f.energy_max_fp as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        node.width = Val::Percent(r * 100.0);
        *bg = BackgroundColor(if f.energy_overload {
            Color::srgb(0.95, 0.25, 0.20)
        } else {
            Color::srgb(0.20, 0.78, 0.96)
        });
    }
    for (m, mut node, mut bg) in &mut queries.qi_fills {
        let f = &runtime.sim.fighters[m.0];
        let r = if f.qi_max > 0 {
            (f.qi.max(0) as f32 / f.qi_max as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        node.width = Val::Percent(r * 100.0);
        *bg = BackgroundColor(if f.qi >= 300 {
            Color::srgb(1.0, 0.35, 0.20)
        } else if f.qi >= 100 {
            Color::srgb(0.28, 0.85, 1.0)
        } else {
            Color::srgb(0.22, 0.48, 0.88)
        });
    }
    for (m, mut node) in &mut queries.fz_fills {
        let f = &runtime.sim.fighters[m.0];
        let r = if f.fzqi_max_fp > 0 {
            (f.fzqi_fp.max(0) as f32 / f.fzqi_max_fp as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        node.width = Val::Percent(r * 100.0);
    }

    for mut txt in &mut queries.timer_q {
        let secs = runtime.sim.round_timer_secs;
        **txt = if secs < 0 {
            if is_training {
                "TRAIN".to_string()
            } else {
                "INF".to_string()
            }
        } else {
            format!("{secs:02}")
        };
    }

    if let Some(ref reg) = char_reg {
        for slot in 0..2 {
            let f = &runtime.sim.fighters[slot];
            if let Some(v) = reg.0.get(f.variant_index) {
                let disp = sanitize_ui_name(&v.character.id, &v.character.name);
                for (m, mut t) in &mut queries.name_q {
                    if m.0 == slot && **t != disp {
                        **t = disp.clone();
                    }
                }
                if let Some(ref mut vis) = hud_vis {
                    if vis.last_portrait_id[slot] != v.character.id {
                        vis.last_portrait_id[slot] = v.character.id.clone();
                        if let Some(p) = &v.character.portrait_path {
                            if let Some(h) = ui_assets.get_or_load_image(p, &asset_server) {
                                for (pm, mut img) in &mut queries.portrait_q {
                                    if pm.0 == slot {
                                        img.image = h.clone();
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    for (m, mut t) in &mut queries.badge_q {
        let f = &runtime.sim.fighters[m.0];
        let mut parts = Vec::new();
        if let Some(v) = char_reg.as_ref().and_then(|r| r.0.get(f.variant_index)) {
            if v.character.id != "ichigo" && v.character.id != "naruto" {
                parts.push(v.character.id.to_uppercase());
            }
        }
        if f.buff_attack_ticks_left > 0 {
            parts.push(format!("+{}% ATK", f.buff_attack_bonus_pct));
        }
        if f.buff_defense_ticks_left > 0 {
            parts.push(format!("+{}% DEF", f.buff_defense_bonus_pct));
        }
        **t = parts.join(" | ");
    }

    for (m, mut t) in &mut queries.qi_txt_q {
        let f = &runtime.sim.fighters[m.0];
        let lv = (f.qi / 100).clamp(0, 3);
        **t = format!("QI Lv.{lv} ({})", f.qi);
    }
    for (m, mut t) in &mut queries.fz_txt_q {
        let f = &runtime.sim.fighters[m.0];
        if f.assist_id.is_none() {
            **t = "ASSIST: NONE".into();
        } else if f.fzqi_fp >= f.fzqi_max_fp {
            **t = format!("FZ: READY ({})", f.assist_id.as_deref().unwrap_or(""));
        } else {
            let pct = ((f.fzqi_fp.max(0) * 100) / (100 * FP_SCALE)).min(99);
            **t = format!("FZ: {pct}%");
        }
    }

    if let Some(series) = series {
        for (m, mut t) in &mut queries.combo_q {
            let hits = if m.0 == 0 {
                series.p1_combo_display
            } else {
                series.p2_combo_display
            };
            **t = if hits >= 2 {
                format!("{hits} HITS!")
            } else {
                String::new()
            };
        }
        for (pip, mut bg) in &mut queries.pip_q {
            let wins = if pip.player == 0 {
                series.p1_wins
            } else {
                series.p2_wins
            };
            *bg = BackgroundColor(if wins_needed == 0 {
                Color::srgba(0.1, 0.1, 0.1, 0.25)
            } else if wins > pip.pip_idx {
                Color::srgb(1.0, 0.80, 0.18)
            } else {
                Color::srgba(0.15, 0.16, 0.22, 0.85)
            });
        }
    }

    if let Some(ref lan) = lan_rt {
        let rtt = lan.driver.stats.rtt_ms.map(|v| v as u64);
        let path_lbl = if lan.transport_label.contains("Virtual LAN") {
            "Secure Virtual LAN"
        } else if lan.is_encrypted {
            "Direct P2P"
        } else {
            "LAN UDP"
        };
        let status_lbl = if lan.driver.disconnected {
            "Disconnected"
        } else if lan.driver.network_interrupted {
            "Interrupted"
        } else if lan.driver.session.current_state() != ggrs::SessionState::Running {
            "Syncing"
        } else {
            "Connected"
        };
        let (tier, summary) = format_network_quality_summary(
            rtt,
            path_lbl,
            status_lbl,
            lan.driver.tuning.input_delay,
        );
        for (mut node, mut border) in &mut queries.net_box_q {
            node.display = Display::Flex;
            *border = BorderColor::all(tier.color());
        }
        for (mut t, mut col) in &mut queries.net_txt_q {
            **t = summary.clone();
            col.0 = tier.color();
        }
    } else {
        for (mut node, _) in &mut queries.net_box_q {
            node.display = Display::None;
        }
    }
}

pub fn cleanup_battle_hud(mut commands: Commands, q: Query<Entity, With<BattleHudRoot>>) {
    for ent in &q {
        commands.entity(ent).despawn();
    }
    commands.remove_resource::<HudVisualState>();
}

/// Helper marker attaching a full-screen UI node to auto-despawn on state exit (`DespawnOnExit`).
pub fn screen_root_bundle(state: AppState) -> (Node, DespawnOnExit<AppState>) {
    (
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        DespawnOnExit(state),
    )
}
