//! Bevy 2D camera, multi-page sprite atlas loaders, stage/assist rendering, and sprite sync.

use crate::animation::{swf_sprite_center_offset, AnimationPlayerState};
use crate::asset_root::AssetRoot;
use crate::assets::{SubAtlasFile, STAGE_HEIGHT, STAGE_WIDTH};
use crate::assist::AssistRegistry;
use crate::character::CharacterRegistry;
use crate::simulation::{MatchSimState, FLOOR_SWF_Y_FP, FP_SCALE};
use crate::stage::StageRegistry;
use bevy::camera::ScalingMode;
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Component)]
pub struct FighterSlotMarker(pub usize);

#[derive(Component)]
pub struct ProjectileSpriteMarker(pub u32);

#[derive(Component)]
pub struct AssistSpriteMarker(pub u32);

#[derive(Component, Default)]
pub struct StageLayerMarker {
    pub stage_id: String,
    pub layer_name: String,
    pub pinned_to_camera: bool,
    pub parallax: f32,
    pub base_cx: f32,
    pub base_cy: f32,
    pub layer_w: f32,
    pub layer_h: f32,
    pub z: f32,
}

#[derive(Component)]
pub struct NestedSpriteMarker {
    pub slot: usize,
    pub sprite_id: u32,
}

#[derive(Resource, Clone)]
pub struct StageRegistryResource(pub StageRegistry);

#[derive(Resource, Clone)]
pub struct AssistRegistryResource(pub AssistRegistry);

#[derive(Clone, Debug, Default)]
pub struct StageAtlasBundle {
    pub pages: Vec<PageAtlasHandle>,
    pub layer_slots: HashMap<String, (usize, usize)>,
}

#[derive(Resource, Clone, Debug)]
pub struct StageRenderRegistry {
    pub registry: StageRegistry,
    pub atlases: Vec<StageAtlasBundle>,
}

#[derive(Clone, Debug)]
pub struct AssistAtlasBundle {
    pub pages: Vec<PageAtlasHandle>,
    pub frame_slots: HashMap<u32, (usize, usize)>,
    pub projectile_pages: Vec<PageAtlasHandle>,
    pub projectile_slots: HashMap<(String, u32), (usize, usize)>,
}

#[derive(Resource, Clone, Debug)]
pub struct AssistRenderRegistry {
    pub registry: AssistRegistry,
    pub atlases: Vec<AssistAtlasBundle>,
}

#[derive(Clone, Debug)]
pub struct PageAtlasHandle {
    pub image: Handle<Image>,
    pub layout: Handle<TextureAtlasLayout>,
}

#[derive(Clone, Debug)]
pub struct StanceAtlasBundle {
    pub pages: Vec<PageAtlasHandle>,
    pub frame_slots: HashMap<u32, (usize, usize)>,
    pub projectile_pages: Vec<PageAtlasHandle>,
    pub projectile_slots: HashMap<(String, u32), (usize, usize)>,
}

#[derive(Clone, Debug)]
pub struct VariantAtlasBundle {
    pub pages: Vec<PageAtlasHandle>,
    pub frame_slots: HashMap<u32, (usize, usize)>,
    pub projectile_pages: Vec<PageAtlasHandle>,
    pub projectile_slots: HashMap<(String, u32), (usize, usize)>,
    pub nested_pages: Vec<PageAtlasHandle>,
    pub nested_slots: HashMap<(u32, u32), (usize, usize)>,
    pub stances: HashMap<u16, StanceAtlasBundle>,
}

type SubAtlasSlots = HashMap<(String, u32), (usize, usize)>;

fn resolve_bevy_asset_path(path: &Path, asset_root: Option<&AssetRoot>) -> String {
    if let Some(root) = asset_root {
        root.to_bevy_rel_path(path)
    } else {
        path.components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    }
}

fn load_sub_atlas_handles(
    sub_opt: Option<&SubAtlasFile>,
    root_dir: &Path,
    asset_server: &AssetServer,
    layouts: &mut Assets<TextureAtlasLayout>,
    asset_root: Option<&AssetRoot>,
) -> (Vec<PageAtlasHandle>, SubAtlasSlots) {
    let Some(sub) = sub_opt else {
        return (Vec::new(), HashMap::new());
    };
    let mut raw_layouts: Vec<TextureAtlasLayout> = sub
        .pages
        .iter()
        .map(|p| TextureAtlasLayout::new_empty(UVec2::new(p.width, p.height)))
        .collect();
    let mut slots = HashMap::new();
    for (skey, sp) in &sub.sprites {
        for (fk, entry) in &sp.frames {
            if entry.empty {
                continue;
            }
            if let (Ok(fid), Some(page_idx)) = (fk.parse::<u32>(), entry.page) {
                if let Some(layout) = raw_layouts.get_mut(page_idx) {
                    let rect = URect::new(entry.x, entry.y, entry.x + entry.w, entry.y + entry.h);
                    let slot = layout.add_texture(rect);
                    slots.insert((skey.clone(), fid), (page_idx, slot));
                }
            }
        }
    }
    let pages = sub
        .pages
        .iter()
        .zip(raw_layouts)
        .map(|(page_info, layout)| PageAtlasHandle {
            image: asset_server.load(resolve_bevy_asset_path(
                &root_dir.join(&page_info.file),
                asset_root,
            )),
            layout: layouts.add(layout),
        })
        .collect();
    (pages, slots)
}

#[derive(Resource, Clone, Debug)]
pub struct CharacterRenderRegistry {
    pub registry: CharacterRegistry,
    pub atlases: Vec<VariantAtlasBundle>,
}

#[derive(Resource, Default, Clone, Debug)]
pub struct MatchRuntimeState {
    pub sim: MatchSimState,
    pub paused: bool,
}

/// Separate developer clip preview state for P1 so Q/E browsing never mutates `MatchSimState`.
#[derive(Resource, Default, Clone, Debug)]
pub struct DevClipPreviewState {
    pub active: bool,
    pub anim: AnimationPlayerState,
}

#[derive(Resource, Clone)]
pub struct CharacterRegistryResource(pub CharacterRegistry);

pub fn build_render_registry(
    registry: CharacterRegistry,
    asset_server: &AssetServer,
    layouts: &mut Assets<TextureAtlasLayout>,
) -> CharacterRenderRegistry {
    build_render_registry_with_root(registry, asset_server, layouts, None)
}

pub fn build_render_registry_with_root(
    registry: CharacterRegistry,
    asset_server: &AssetServer,
    layouts: &mut Assets<TextureAtlasLayout>,
    asset_root: Option<&AssetRoot>,
) -> CharacterRenderRegistry {
    let mut atlases = Vec::with_capacity(registry.variants.len());

    for variant in &registry.variants {
        let mut raw_layouts: Vec<TextureAtlasLayout> = variant
            .atlas
            .pages
            .iter()
            .map(|p| TextureAtlasLayout::new_empty(UVec2::new(p.width, p.height)))
            .collect();

        let mut frame_slots = HashMap::new();
        for (frame_key, entry) in &variant.atlas.frames {
            if entry.empty {
                continue;
            }
            if let (Ok(fid), Some(page_idx)) = (frame_key.parse::<u32>(), entry.page) {
                let rect = URect::new(entry.x, entry.y, entry.x + entry.w, entry.y + entry.h);
                let slot = raw_layouts[page_idx].add_texture(rect);
                frame_slots.insert(fid, (page_idx, slot));
            }
        }

        let pages = variant
            .atlas
            .pages
            .iter()
            .zip(raw_layouts)
            .map(|(page_info, layout)| {
                let rel_path =
                    resolve_bevy_asset_path(&variant.root_dir.join(&page_info.file), asset_root);
                let image: Handle<Image> = asset_server.load(rel_path);
                let layout_handle = layouts.add(layout);
                PageAtlasHandle {
                    image,
                    layout: layout_handle,
                }
            })
            .collect();

        let (projectile_pages, projectile_slots) = load_sub_atlas_handles(
            variant.projectile_atlas.as_ref(),
            &variant.root_dir,
            asset_server,
            layouts,
            asset_root,
        );
        let (nested_pages, nested_slots_str) = load_sub_atlas_handles(
            variant.nested_atlas.as_ref(),
            &variant.root_dir,
            asset_server,
            layouts,
            asset_root,
        );
        let nested_slots = nested_slots_str
            .into_iter()
            .filter_map(|((k, f), v)| k.parse::<u32>().ok().map(|sid| ((sid, f), v)))
            .collect();

        let mut stances = HashMap::new();
        for stance in &variant.internal_stances {
            let mut s_raw_layouts: Vec<TextureAtlasLayout> = stance
                .atlas
                .pages
                .iter()
                .map(|p| TextureAtlasLayout::new_empty(UVec2::new(p.width, p.height)))
                .collect();
            let mut s_frame_slots = HashMap::new();
            for (frame_key, entry) in &stance.atlas.frames {
                if entry.empty {
                    continue;
                }
                if let (Ok(fid), Some(page_idx)) = (frame_key.parse::<u32>(), entry.page) {
                    let rect = URect::new(entry.x, entry.y, entry.x + entry.w, entry.y + entry.h);
                    let slot = s_raw_layouts[page_idx].add_texture(rect);
                    s_frame_slots.insert(fid, (page_idx, slot));
                }
            }
            let s_pages = stance
                .atlas
                .pages
                .iter()
                .zip(s_raw_layouts)
                .map(|(page_info, layout)| PageAtlasHandle {
                    image: asset_server.load(resolve_bevy_asset_path(
                        &variant.root_dir.join(&page_info.file),
                        asset_root,
                    )),
                    layout: layouts.add(layout),
                })
                .collect();
            let (sp_pages, sp_slots) = load_sub_atlas_handles(
                stance.projectile_atlas.as_ref(),
                &variant.root_dir,
                asset_server,
                layouts,
                asset_root,
            );
            stances.insert(
                stance.root_frame,
                StanceAtlasBundle {
                    pages: s_pages,
                    frame_slots: s_frame_slots,
                    projectile_pages: sp_pages,
                    projectile_slots: sp_slots,
                },
            );
        }

        atlases.push(VariantAtlasBundle {
            pages,
            frame_slots,
            projectile_pages,
            projectile_slots,
            nested_pages,
            nested_slots,
            stances,
        });
    }

    CharacterRenderRegistry { registry, atlases }
}

pub fn build_stage_render_registry(
    registry: StageRegistry,
    asset_server: &AssetServer,
    layouts: &mut Assets<TextureAtlasLayout>,
) -> StageRenderRegistry {
    build_stage_render_registry_with_root(registry, asset_server, layouts, None)
}

pub fn build_stage_render_registry_with_root(
    registry: StageRegistry,
    asset_server: &AssetServer,
    layouts: &mut Assets<TextureAtlasLayout>,
    asset_root: Option<&AssetRoot>,
) -> StageRenderRegistry {
    build_stage_render_registry_for_stage(registry, None, asset_server, layouts, asset_root)
}

/// Build `StageRenderRegistry` lazily loading GPU textures ONLY for `selected_stage_idx` (`None` loads all).
pub fn build_stage_render_registry_for_stage(
    registry: StageRegistry,
    selected_stage_idx: Option<usize>,
    asset_server: &AssetServer,
    layouts: &mut Assets<TextureAtlasLayout>,
    asset_root: Option<&AssetRoot>,
) -> StageRenderRegistry {
    let mut atlases = Vec::with_capacity(registry.stages.len());
    for (idx, st) in registry.stages.iter().enumerate() {
        if selected_stage_idx.is_some_and(|sel| sel != idx) {
            atlases.push(StageAtlasBundle::default());
            continue;
        }
        let mut raw_layouts: Vec<TextureAtlasLayout> = st
            .atlas
            .pages
            .iter()
            .map(|p| TextureAtlasLayout::new_empty(UVec2::new(p.width, p.height)))
            .collect();
        let mut layer_slots = HashMap::new();
        for (lname, fv) in &st.atlas.frames {
            let rect = URect::new(fv.x, fv.y, fv.x + fv.w, fv.y + fv.h);
            let slot = raw_layouts[fv.page].add_texture(rect);
            layer_slots.insert(lname.clone(), (fv.page, slot));
        }
        let pages = st
            .atlas
            .pages
            .iter()
            .zip(raw_layouts)
            .map(|(pi, layout)| PageAtlasHandle {
                image: asset_server.load(resolve_bevy_asset_path(
                    &st.root_dir.join(&pi.file),
                    asset_root,
                )),
                layout: layouts.add(layout),
            })
            .collect();
        atlases.push(StageAtlasBundle { pages, layer_slots });
    }
    StageRenderRegistry { registry, atlases }
}

pub fn build_assist_render_registry(
    registry: AssistRegistry,
    asset_server: &AssetServer,
    layouts: &mut Assets<TextureAtlasLayout>,
) -> AssistRenderRegistry {
    build_assist_render_registry_with_root(registry, asset_server, layouts, None, None)
}

pub fn build_assist_render_registry_with_root(
    registry: AssistRegistry,
    asset_server: &AssetServer,
    layouts: &mut Assets<TextureAtlasLayout>,
    asset_root: Option<&AssetRoot>,
    selected: Option<&[usize]>,
) -> AssistRenderRegistry {
    let mut atlases = Vec::with_capacity(registry.assists.len());
    for (a_idx, a) in registry.assists.iter().enumerate() {
        // Lazy like stages: only selected assists upload textures (all 14 eager = 82 MiB RGBA).
        if selected.is_some_and(|sel| !sel.contains(&a_idx)) {
            atlases.push(AssistAtlasBundle {
                pages: Vec::new(),
                frame_slots: HashMap::new(),
                projectile_pages: Vec::new(),
                projectile_slots: HashMap::new(),
            });
            continue;
        }
        let mut raw_layouts: Vec<TextureAtlasLayout> = a
            .atlas
            .pages
            .iter()
            .map(|p| TextureAtlasLayout::new_empty(UVec2::new(p.width, p.height)))
            .collect();
        let mut frame_slots = HashMap::new();
        for (fk, fv) in &a.atlas.frames {
            if fv.empty {
                continue;
            }
            if let (Ok(fid), Some(page_idx)) = (fk.parse::<u32>(), fv.page) {
                let rect = URect::new(fv.x, fv.y, fv.x + fv.w, fv.y + fv.h);
                let slot = raw_layouts[page_idx].add_texture(rect);
                frame_slots.insert(fid, (page_idx, slot));
            }
        }
        let pages = a
            .atlas
            .pages
            .iter()
            .zip(raw_layouts)
            .map(|(pi, layout)| PageAtlasHandle {
                image: asset_server.load(resolve_bevy_asset_path(
                    &a.root_dir.join(&pi.file),
                    asset_root,
                )),
                layout: layouts.add(layout),
            })
            .collect();
        let (projectile_pages, projectile_slots) = load_sub_atlas_handles(
            a.projectile_atlas.as_ref(),
            &a.root_dir,
            asset_server,
            layouts,
            asset_root,
        );
        atlases.push(AssistAtlasBundle {
            pages,
            frame_slots,
            projectile_pages,
            projectile_slots,
        });
    }
    AssistRenderRegistry { registry, atlases }
}

/// Spawn the persistent main 2D camera once at `Boot` (never duplicated across menu transitions).
pub fn ensure_persistent_camera(
    mut commands: Commands,
    existing_cam: Query<Entity, With<Camera2d>>,
) {
    if !existing_cam.is_empty() {
        return;
    }
    commands.spawn((
        Camera2d,
        Projection::from(OrthographicProjection {
            scaling_mode: ScalingMode::AutoMin {
                min_width: STAGE_WIDTH as f32,
                min_height: STAGE_HEIGHT as f32,
            },
            ..OrthographicProjection::default_2d()
        }),
    ));
}

/// Reset camera back to origin when leaving gameplay for menu screens.
pub fn reset_camera_to_origin(mut cams: Query<&mut Transform, With<Camera2d>>) {
    for mut tf in &mut cams {
        tf.translation.x = 0.0;
        tf.translation.y = 0.0;
    }
}

/// Spawn fighter slot sprites on entering `InMatch` if not already present (idempotent).
pub fn spawn_fighter_slot_entities(
    mut commands: Commands,
    render_reg: Option<Res<CharacterRenderRegistry>>,
    runtime: Option<Res<MatchRuntimeState>>,
    existing: Query<&FighterSlotMarker>,
) {
    let (Some(render_reg), Some(runtime)) = (render_reg, runtime) else {
        return;
    };
    if !existing.is_empty() {
        return;
    }
    let floor_bevy_y = -(FLOOR_SWF_Y_FP as f32 / FP_SCALE as f32);

    for (slot, fighter) in runtime.sim.fighters.iter().enumerate() {
        let initial_variant = fighter.variant_index;
        let initial_sprite = if let Some(var_atlas) = render_reg.atlases.get(initial_variant) {
            if let Some((page_idx, atlas_slot)) = var_atlas.frame_slots.get(&1) {
                let page = &var_atlas.pages[*page_idx];
                Sprite::from_atlas_image(
                    page.image.clone(),
                    TextureAtlas {
                        layout: page.layout.clone(),
                        index: *atlas_slot,
                    },
                )
            } else {
                Sprite::default()
            }
        } else {
            Sprite::default()
        };

        let init_x = fighter.x_fp as f32 / FP_SCALE as f32;
        commands.spawn((
            FighterSlotMarker(slot),
            initial_sprite,
            Transform::from_xyz(init_x, floor_bevy_y, 1.0 + slot as f32 * 0.1),
        ));
    }
}

/// Despawn all match-scoped 2D world entities (`FighterSlotMarker`, `StageLayerMarker`,
/// `ProjectileSpriteMarker`, `AssistSpriteMarker`, `NestedSpriteMarker`) cleanly on return to menus.
#[allow(clippy::type_complexity)]
pub fn despawn_match_entities(
    mut commands: Commands,
    q: Query<
        Entity,
        Or<(
            With<FighterSlotMarker>,
            With<StageLayerMarker>,
            With<ProjectileSpriteMarker>,
            With<AssistSpriteMarker>,
            With<NestedSpriteMarker>,
        )>,
    >,
) {
    for ent in &q {
        commands.entity(ent).despawn();
    }
}

pub fn setup_combat_scene(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
    registry_res: Res<CharacterRegistryResource>,
    stage_res: Option<Res<StageRegistryResource>>,
    assist_res: Option<Res<AssistRegistryResource>>,
) {
    let render_reg = build_render_registry(registry_res.0.clone(), &asset_server, &mut layouts);
    if let Some(st) = stage_res {
        let stage_render = build_stage_render_registry(st.0.clone(), &asset_server, &mut layouts);
        commands.insert_resource(stage_render);
    }
    if let Some(ar) = assist_res {
        let assist_render = build_assist_render_registry(ar.0.clone(), &asset_server, &mut layouts);
        commands.insert_resource(assist_render);
    }

    commands.spawn((
        Camera2d,
        Projection::from(OrthographicProjection {
            scaling_mode: ScalingMode::AutoMin {
                min_width: STAGE_WIDTH as f32,
                min_height: STAGE_HEIGHT as f32,
            },
            ..OrthographicProjection::default_2d()
        }),
    ));

    let floor_bevy_y = -(FLOOR_SWF_Y_FP as f32 / FP_SCALE as f32);

    for slot in 0..2 {
        let initial_variant = if slot == 0 {
            0
        } else {
            1.min(render_reg.atlases.len().saturating_sub(1))
        };
        let initial_sprite = if let Some(var_atlas) = render_reg.atlases.get(initial_variant) {
            if let Some((page_idx, atlas_slot)) = var_atlas.frame_slots.get(&1) {
                let page = &var_atlas.pages[*page_idx];
                Sprite::from_atlas_image(
                    page.image.clone(),
                    TextureAtlas {
                        layout: page.layout.clone(),
                        index: *atlas_slot,
                    },
                )
            } else {
                Sprite::default()
            }
        } else {
            Sprite::default()
        };

        let init_x = if slot == 0 { -160.0 } else { 160.0 };
        commands.spawn((
            FighterSlotMarker(slot),
            initial_sprite,
            Transform::from_xyz(init_x, floor_bevy_y, 1.0 + slot as f32 * 0.1),
        ));
    }

    commands.insert_resource(render_reg);
}

/// Strictly presentation-only camera tracking & stage layer synchronization (never mutates `MatchSimState`).
#[allow(clippy::type_complexity)]
pub fn sync_stage_layers_and_camera(
    mut commands: Commands,
    runtime: Option<Res<MatchRuntimeState>>,
    stage_render: Option<Res<StageRenderRegistry>>,
    mut cam_query: Query<&mut Transform, (With<Camera2d>, Without<StageLayerMarker>)>,
    mut layer_query: Query<
        (Entity, &StageLayerMarker, &mut Sprite, &mut Transform),
        Without<Camera2d>,
    >,
) {
    let Some(runtime) = runtime else {
        return;
    };
    let p0x = runtime.sim.fighters[0].x_fp as f32 / FP_SCALE as f32;
    let p0y = runtime.sim.fighters[0].y_fp as f32 / FP_SCALE as f32;
    let p1x = runtime.sim.fighters[1].x_fp as f32 / FP_SCALE as f32;
    let p1y = runtime.sim.fighters[1].y_fp as f32 / FP_SCALE as f32;
    let mid_x = (p0x + p1x) * 0.5;
    let st_left = runtime.sim.stage.left_fp as f32 / FP_SCALE as f32;
    let st_right = runtime.sim.stage.right_fp as f32 / FP_SCALE as f32;
    let st_w = (st_right - st_left).max(1.0);
    let half_view = STAGE_WIDTH as f32 * 0.5;
    let min_cam_x = st_left + half_view;
    let max_cam_x = st_right - half_view;
    let cam_x = if st_w <= STAGE_WIDTH as f32 {
        (st_left + st_right) * 0.5
    } else {
        mid_x.clamp(min_cam_x, max_cam_x)
    };
    let pan_frac = if max_cam_x > min_cam_x {
        ((cam_x - min_cam_x) / (max_cam_x - min_cam_x)).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let stage_center_x = (st_left + st_right) * 0.5;
    let bottom_px = runtime.sim.stage.player_bottom_fp as f32 / FP_SCALE as f32;
    let cam_y = if bottom_px > 300.0 {
        -(bottom_px - 270.0)
    } else {
        0.0
    };

    for mut ct in &mut cam_query {
        ct.translation.x = cam_x;
        ct.translation.y = cam_y;
    }

    let cur_stage_id = &runtime.sim.stage.stage_id;
    let mut has_stage = false;
    for (ent, marker, mut sprite, mut tf) in &mut layer_query {
        if &marker.stage_id != cur_stage_id {
            commands.entity(ent).despawn();
        } else {
            has_stage = true;
            if marker.pinned_to_camera {
                let extra_w = (marker.layer_w - STAGE_WIDTH as f32).max(0.0);
                tf.translation.x = cam_x + (0.5 - pan_frac) * extra_w;
                tf.translation.y = cam_y;
                tf.translation.z = marker.z;
            } else if marker.layer_name == "front" {
                // Match `MapMain.render`: subtle foreground parallax + optical alpha fade on fighter overlap.
                tf.translation.x = marker.base_cx + (cam_x - stage_center_x) * 0.1;
                tf.translation.y = marker.base_cy;
                tf.translation.z = marker.z;
            }
            if marker.layer_name == "front" || marker.layer_name == "front_fix" {
                let left = tf.translation.x - marker.layer_w * 0.5;
                let right = tf.translation.x + marker.layer_w * 0.5;
                let top_swf = -(tf.translation.y + marker.layer_h * 0.5);
                let bot_swf = -(tf.translation.y - marker.layer_h * 0.5);
                let overlaps = [(p0x, p0y), (p1x, p1y)].iter().any(|&(fx, fy)| {
                    fx + 25.0 >= left && fx - 25.0 <= right && fy >= top_swf && fy - 70.0 <= bot_swf
                });
                sprite.color = Color::srgba(1.0, 1.0, 1.0, if overlaps { 0.5 } else { 1.0 });
            }
        }
    }

    if !has_stage {
        if let Some(sr) = stage_render {
            if let Some((idx, st_assets)) = sr.registry.get_by_id(cur_stage_id) {
                let bundle = &sr.atlases[idx];
                for layer in &st_assets.layers.layers {
                    // `floor` contains Flash debug collision boxes (`visible=false` in `MapMain`).
                    if layer.name == "floor" {
                        continue;
                    }
                    let Some(&(page_idx, slot)) = bundle.layer_slots.get(&layer.name) else {
                        continue;
                    };
                    let page = &bundle.pages[page_idx];
                    let sprite = Sprite::from_atlas_image(
                        page.image.clone(),
                        TextureAtlas {
                            layout: page.layout.clone(),
                            index: slot,
                        },
                    );
                    let base_cx = layer.world_x + layer.w as f32 * 0.5;
                    let base_cy = -(layer.world_y + layer.h as f32 * 0.5);
                    let extra_w = (layer.w as f32 - STAGE_WIDTH as f32).max(0.0);
                    let cx = if layer.pinned_to_camera {
                        cam_x + (0.5 - pan_frac) * extra_w
                    } else if layer.name == "front" {
                        base_cx + (cam_x - stage_center_x) * 0.1
                    } else {
                        base_cx
                    };
                    let cy = if layer.pinned_to_camera {
                        cam_y
                    } else {
                        base_cy
                    };
                    let z = if layer.pinned_to_camera {
                        -20.0
                    } else if layer.z_order >= 10 {
                        4.0 + (layer.z_order - 10) as f32 * 0.1
                    } else {
                        -10.0 + layer.z_order as f32
                    };
                    commands.spawn((
                        StageLayerMarker {
                            stage_id: cur_stage_id.clone(),
                            layer_name: layer.name.clone(),
                            pinned_to_camera: layer.pinned_to_camera,
                            parallax: layer.parallax,
                            base_cx,
                            base_cy,
                            layer_w: layer.w as f32,
                            layer_h: layer.h as f32,
                            z,
                        },
                        sprite,
                        Transform::from_xyz(cx, cy, z),
                    ));
                }
            }
        }
    }
}

pub fn sync_fighter_sprites(
    runtime: Option<Res<MatchRuntimeState>>,
    dev_preview: Option<Res<DevClipPreviewState>>,
    render_reg: Option<Res<CharacterRenderRegistry>>,
    mut query: Query<(
        &FighterSlotMarker,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let (Some(runtime), Some(render_reg)) = (runtime, render_reg) else {
        return;
    };
    let dev_active = dev_preview.as_ref().is_some_and(|d| d.active);

    for (slot, mut sprite, mut transform, mut visibility) in &mut query {
        let Some(fighter) = runtime.sim.fighters.get(slot.0) else {
            continue;
        };
        let Some(variant) = render_reg.registry.get(fighter.variant_index) else {
            continue;
        };
        let Some(atlas_bundle) = render_reg.atlases.get(fighter.variant_index) else {
            continue;
        };

        let active_anim = if slot.0 == 0 && dev_active {
            &dev_preview.as_ref().expect("dev_preview active").anim
        } else {
            &fighter.anim
        };
        let stance_frame = if slot.0 == 0 && dev_active {
            0
        } else {
            fighter.active_stance_frame
        };
        let active_clips = variant.active_clips(stance_frame);
        let source_frame = active_anim.current_source_frame(active_clips).unwrap_or(1);
        let replaced_by_nested = !(slot.0 == 0 && dev_active)
            && variant.active_stance(stance_frame).is_none()
            && fighter.nested_children.iter().any(|nc| {
                variant
                    .nested_animations
                    .children
                    .iter()
                    .find(|c| c.sprite_id == nc.sprite_id)
                    .and_then(|c| {
                        c.placements.iter().find(|p| {
                            p.visible
                                && p.replaces_parent
                                && source_frame >= p.parent_frame_start
                                && source_frame <= p.parent_frame_end
                        })
                    })
                    .is_some()
            });
        if replaced_by_nested {
            *visibility = Visibility::Hidden;
            continue;
        }
        let active_atlas = variant.active_atlas(stance_frame);
        let frame_entry = active_atlas.frames.get(&source_frame.to_string());
        let (px, py) = fighter.bevy_pos_pixels();

        let Some(fe) = frame_entry else {
            *visibility = Visibility::Hidden;
            continue;
        };
        if fe.empty {
            *visibility = Visibility::Hidden;
            continue;
        }
        let (stance_pages, stance_slots) = match variant
            .active_stance(stance_frame)
            .and_then(|s| atlas_bundle.stances.get(&s.root_frame))
        {
            Some(sb) => (&sb.pages, &sb.frame_slots),
            None => (&atlas_bundle.pages, &atlas_bundle.frame_slots),
        };
        let Some(&(page_idx, atlas_slot)) = stance_slots.get(&source_frame) else {
            *visibility = Visibility::Hidden;
            continue;
        };

        *visibility = Visibility::Visible;
        let page = &stance_pages[page_idx];
        if sprite.image != page.image {
            sprite.image = page.image.clone();
        }
        sprite.texture_atlas = Some(TextureAtlas {
            layout: page.layout.clone(),
            index: atlas_slot,
        });
        sprite.flip_x = !fighter.facing_right;

        let (cx, cy) = swf_sprite_center_offset(fe, fighter.facing_right);
        transform.translation.x = px + cx;
        transform.translation.y = py + cy;
    }
}

type SyncSpriteItem<'w, M> = (
    Entity,
    &'w M,
    &'w mut Sprite,
    &'w mut Transform,
    &'w mut Visibility,
);

/// Synchronize active projectile sprites (`SkillEntityState`), animated nested child layers (`frame > 1`),
/// and active `AssistEntityState` sprites.
pub fn sync_projectiles_and_nested_sprites(
    mut commands: Commands,
    runtime: Option<Res<MatchRuntimeState>>,
    render_reg: Option<Res<CharacterRenderRegistry>>,
    assist_render: Option<Res<AssistRenderRegistry>>,
    mut proj_query: Query<
        SyncSpriteItem<ProjectileSpriteMarker>,
        (Without<NestedSpriteMarker>, Without<AssistSpriteMarker>),
    >,
    mut assist_query: Query<
        SyncSpriteItem<AssistSpriteMarker>,
        (Without<ProjectileSpriteMarker>, Without<NestedSpriteMarker>),
    >,
    mut nested_query: Query<
        SyncSpriteItem<NestedSpriteMarker>,
        (Without<ProjectileSpriteMarker>, Without<AssistSpriteMarker>),
    >,
) {
    let (Some(runtime), Some(render_reg)) = (runtime, render_reg) else {
        return;
    };

    // 1. Projectiles (`Bullet` / `SkillEntityState`)
    let active_proj_ids: HashSet<u32> = runtime
        .sim
        .projectiles
        .iter()
        .map(|p| p.entity_id)
        .collect();
    let mut existing_proj: HashMap<u32, Entity> = HashMap::new();
    for (ent, marker, _, _, _) in &proj_query {
        if active_proj_ids.contains(&marker.0) {
            existing_proj.insert(marker.0, ent);
        } else {
            commands.entity(ent).despawn();
        }
    }

    for proj in &runtime.sim.projectiles {
        let (proj_atlas, is_multi_attacker, p_pages, p_slots) =
            if let Some(a_idx) = proj.owner_assist_index {
                let Some(assist_res) = assist_render.as_deref() else {
                    continue;
                };
                let Some(assist_assets) = assist_res.registry.get(a_idx) else {
                    continue;
                };
                let Some(assist_bundle) = assist_res.atlases.get(a_idx) else {
                    continue;
                };
                let Some(pa) = assist_assets.projectile_atlas.as_ref() else {
                    continue;
                };
                (
                    pa,
                    assist_assets
                        .projectiles
                        .attacker_placements
                        .contains_key(&proj.projectile_id),
                    &assist_bundle.projectile_pages,
                    &assist_bundle.projectile_slots,
                )
            } else {
                let Some(variant) = render_reg.registry.get(proj.owner_variant_index) else {
                    continue;
                };
                let Some(bundle) = render_reg.atlases.get(proj.owner_variant_index) else {
                    continue;
                };
                let Some(pa) = variant.active_projectile_atlas(proj.owner_stance_frame) else {
                    continue;
                };
                let (pp, ps) = match variant
                    .active_stance(proj.owner_stance_frame)
                    .and_then(|s| bundle.stances.get(&s.root_frame))
                {
                    Some(sb) => (&sb.projectile_pages, &sb.projectile_slots),
                    None => (&bundle.projectile_pages, &bundle.projectile_slots),
                };
                (
                    pa,
                    variant
                        .active_projectiles(proj.owner_stance_frame)
                        .attacker_placements
                        .contains_key(&proj.projectile_id),
                    pp,
                    ps,
                )
            };
        let atlas_key =
            if proj.kind == crate::simulation::SkillEntityKind::Attacker && is_multi_attacker {
                format!("{}#{}", proj.projectile_id, proj.sprite_id)
            } else {
                proj.projectile_id.clone()
            };
        let Some(sp_atlas) = proj_atlas.sprites.get(&atlas_key) else {
            continue;
        };
        let fe_opt = sp_atlas.frames.get(&proj.anim_frame.to_string());
        let slot_opt = p_slots.get(&(atlas_key, proj.anim_frame));

        let wx = proj.x_fp as f32 / FP_SCALE as f32;
        let wy = -(proj.y_fp as f32 / FP_SCALE as f32);
        let sx = proj.scale_x_fp as f32 / FP_SCALE as f32;
        let sy = proj.scale_y_fp as f32 / FP_SCALE as f32;

        if let (Some(fe), Some(&(page_idx, atlas_slot))) = (fe_opt, slot_opt) {
            if fe.empty {
                if let Some(&ent) = existing_proj.get(&proj.entity_id) {
                    if let Ok((_, _, _, _, mut vis)) = proj_query.get_mut(ent) {
                        *vis = Visibility::Hidden;
                    }
                }
                continue;
            }
            let page = &p_pages[page_idx];
            let (cx, cy) = swf_sprite_center_offset(fe, proj.facing_right);
            let tx = wx + cx * sx;
            let ty = wy + cy * sy;

            if let Some(&ent) = existing_proj.get(&proj.entity_id) {
                if let Ok((_, _, mut sprite, mut transform, mut vis)) = proj_query.get_mut(ent) {
                    if sprite.image != page.image {
                        sprite.image = page.image.clone();
                    }
                    sprite.texture_atlas = Some(TextureAtlas {
                        layout: page.layout.clone(),
                        index: atlas_slot,
                    });
                    sprite.flip_x = !proj.facing_right;
                    transform.translation = Vec3::new(tx, ty, 3.0);
                    transform.scale = Vec3::new(sx, sy, 1.0);
                    *vis = Visibility::Visible;
                }
            } else {
                let mut sprite = Sprite::from_atlas_image(
                    page.image.clone(),
                    TextureAtlas {
                        layout: page.layout.clone(),
                        index: atlas_slot,
                    },
                );
                sprite.flip_x = !proj.facing_right;
                commands.spawn((
                    ProjectileSpriteMarker(proj.entity_id),
                    sprite,
                    Transform::from_xyz(tx, ty, 3.0).with_scale(Vec3::new(sx, sy, 1.0)),
                    Visibility::Visible,
                ));
            }
        }
    }

    // 2. Animated multi-frame nested child MovieClip overlays
    // Render frames `1..N` if `replaces_parent` (parent hidden to avoid double-drawing baked f1),
    // otherwise render `nc.frame > 1` on top of underlying parent shapes.
    let mut desired_nested: HashSet<(usize, u32)> = HashSet::new();
    for (slot_idx, fighter) in runtime.sim.fighters.iter().enumerate() {
        let Some(variant) = render_reg.registry.get(fighter.variant_index) else {
            continue;
        };
        if variant.active_stance(fighter.active_stance_frame).is_some() {
            continue;
        }
        let parent_sf = fighter
            .anim
            .current_source_frame(&variant.animations.clips)
            .unwrap_or(1);
        for nc in &fighter.nested_children {
            let replaces = variant
                .nested_animations
                .children
                .iter()
                .find(|c| c.sprite_id == nc.sprite_id)
                .and_then(|c| {
                    c.placements.iter().find(|p| {
                        p.visible
                            && parent_sf >= p.parent_frame_start
                            && parent_sf <= p.parent_frame_end
                    })
                })
                .map(|p| p.replaces_parent)
                .unwrap_or(false);
            if replaces || nc.frame > 1 {
                desired_nested.insert((slot_idx, nc.sprite_id));
            }
        }
    }

    let mut existing_nested: HashMap<(usize, u32), Entity> = HashMap::new();
    for (ent, marker, _, _, _) in &nested_query {
        let key = (marker.slot, marker.sprite_id);
        if desired_nested.contains(&key) {
            existing_nested.insert(key, ent);
        } else {
            commands.entity(ent).despawn();
        }
    }

    for (slot_idx, fighter) in runtime.sim.fighters.iter().enumerate() {
        let Some(variant) = render_reg.registry.get(fighter.variant_index) else {
            continue;
        };
        let Some(bundle) = render_reg.atlases.get(fighter.variant_index) else {
            continue;
        };
        let Some(nested_atlas) = variant.nested_atlas.as_ref() else {
            continue;
        };
        let Some(parent_sf) = fighter.anim.current_source_frame(&variant.animations.clips) else {
            continue;
        };
        let (px, py) = fighter.bevy_pos_pixels();
        let dir_sign = if fighter.facing_right { 1.0 } else { -1.0 };

        for nc in &fighter.nested_children {
            let Some(child_def) = variant
                .nested_animations
                .children
                .iter()
                .find(|c| c.sprite_id == nc.sprite_id)
            else {
                continue;
            };
            let Some(placement) = child_def.placements.iter().find(|p| {
                p.visible && parent_sf >= p.parent_frame_start && parent_sf <= p.parent_frame_end
            }) else {
                continue;
            };
            if !placement.replaces_parent && nc.frame <= 1 {
                continue;
            }
            let Some(sp_atlas) = nested_atlas.sprites.get(&nc.sprite_id.to_string()) else {
                continue;
            };
            let Some(fe) = sp_atlas.frames.get(&nc.frame.to_string()) else {
                continue;
            };
            if fe.empty {
                continue;
            }
            let Some(&(page_idx, atlas_slot)) = bundle.nested_slots.get(&(nc.sprite_id, nc.frame))
            else {
                continue;
            };

            let m = placement.matrix;
            let cx_local = fe.offset_x as f32 + fe.w as f32 * 0.5;
            let cy_local = fe.offset_y as f32 + fe.h as f32 * 0.5;
            let swf_x = m.a * cx_local + m.c * cy_local + m.tx;
            let swf_y = m.b * cx_local + m.d * cy_local + m.ty;
            let wx = px + dir_sign * swf_x;
            let wy = py - swf_y;

            let rot_z = -(m.b.atan2(m.a)) * dir_sign;
            let sx = (m.a * m.a + m.b * m.b).sqrt();
            let sy = (m.c * m.c + m.d * m.d).sqrt();
            let cx = placement.color_transform;
            let tint = Color::srgba(
                cx.r_mult.clamp(0.0, 2.0),
                cx.g_mult.clamp(0.0, 2.0),
                cx.b_mult.clamp(0.0, 2.0),
                cx.a_mult.clamp(0.0, 1.0),
            );
            let page = &bundle.nested_pages[page_idx];
            let z = 1.5 + slot_idx as f32 * 0.1;

            if let Some(&ent) = existing_nested.get(&(slot_idx, nc.sprite_id)) {
                if let Ok((_, _, mut sprite, mut transform, mut vis)) = nested_query.get_mut(ent) {
                    if sprite.image != page.image {
                        sprite.image = page.image.clone();
                    }
                    sprite.texture_atlas = Some(TextureAtlas {
                        layout: page.layout.clone(),
                        index: atlas_slot,
                    });
                    sprite.flip_x = !fighter.facing_right;
                    sprite.color = tint;
                    transform.translation = Vec3::new(wx, wy, z);
                    transform.rotation = Quat::from_rotation_z(rot_z);
                    transform.scale = Vec3::new(sx, sy, 1.0);
                    *vis = Visibility::Visible;
                }
            } else {
                let mut sprite = Sprite::from_atlas_image(
                    page.image.clone(),
                    TextureAtlas {
                        layout: page.layout.clone(),
                        index: atlas_slot,
                    },
                );
                sprite.flip_x = !fighter.facing_right;
                sprite.color = tint;
                commands.spawn((
                    NestedSpriteMarker {
                        slot: slot_idx,
                        sprite_id: nc.sprite_id,
                    },
                    sprite,
                    Transform {
                        translation: Vec3::new(wx, wy, z),
                        rotation: Quat::from_rotation_z(rot_z),
                        scale: Vec3::new(sx, sy, 1.0),
                    },
                    Visibility::Visible,
                ));
            }
        }
    }

    // 3. Active Assist entities (`AssistEntityState`)
    let active_assist_ids: HashSet<u32> = runtime.sim.assists.iter().map(|a| a.entity_id).collect();
    let mut existing_assists: HashMap<u32, Entity> = HashMap::new();
    for (ent, marker, _, _, _) in &assist_query {
        if active_assist_ids.contains(&marker.0) {
            existing_assists.insert(marker.0, ent);
        } else {
            commands.entity(ent).despawn();
        }
    }
    if let Some(ar) = assist_render {
        for assist in &runtime.sim.assists {
            let Some(a_assets) = ar.registry.get(assist.assist_index) else {
                continue;
            };
            let Some(a_bundle) = ar.atlases.get(assist.assist_index) else {
                continue;
            };
            let fe_opt = a_assets.atlas.frames.get(&assist.anim_frame.to_string());
            let slot_opt = a_bundle.frame_slots.get(&assist.anim_frame);
            if let (Some(fe), Some(&(page_idx, atlas_slot))) = (fe_opt, slot_opt) {
                if fe.empty {
                    continue;
                }
                let wx = assist.x_fp as f32 / FP_SCALE as f32;
                let wy = -(assist.y_fp as f32 / FP_SCALE as f32);
                let (cx, cy) = swf_sprite_center_offset(fe, assist.facing_right);
                let page = &a_bundle.pages[page_idx];
                if let Some(&ent) = existing_assists.get(&assist.entity_id) {
                    if let Ok((_, _, mut sprite, mut transform, mut vis)) =
                        assist_query.get_mut(ent)
                    {
                        if sprite.image != page.image {
                            sprite.image = page.image.clone();
                        }
                        sprite.texture_atlas = Some(TextureAtlas {
                            layout: page.layout.clone(),
                            index: atlas_slot,
                        });
                        sprite.flip_x = !assist.facing_right;
                        transform.translation = Vec3::new(wx + cx, wy + cy, 2.5);
                        *vis = Visibility::Visible;
                    }
                } else {
                    let mut sprite = Sprite::from_atlas_image(
                        page.image.clone(),
                        TextureAtlas {
                            layout: page.layout.clone(),
                            index: atlas_slot,
                        },
                    );
                    sprite.flip_x = !assist.facing_right;
                    commands.spawn((
                        AssistSpriteMarker(assist.entity_id),
                        sprite,
                        Transform::from_xyz(wx + cx, wy + cy, 2.5),
                        Visibility::Visible,
                    ));
                }
            }
        }
    }
}
