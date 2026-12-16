use std::collections::HashMap;

use bevy::prelude::*;

use crate::world_assets::{
    scene::{camera::main_cam::MainCamera, objects::center_target::CenterTarget},
    shared::cell::Cell,
};
use bevy::{
    asset::RenderAssetUsages,
    math::Vec3,
    mesh::{Indices, Mesh, PrimitiveTopology},
};
const CELL_RAD: f32 = 10.0;
const WATER_TEXTURE_SCALE: f32 = 0.98;
const DEFAULT_MAP_RADIUS: i32 = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MapTerrain {
    #[default]
    Water,
    Island,
    Cliff,
    Rock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapTile {
    pub q: i32,
    pub r: i32,
    pub terrain: MapTerrain,
}

#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct CartographerMap {
    pub tiles: Vec<MapTile>,
}

impl Default for CartographerMap {
    fn default() -> Self {
        let mut tiles = Vec::new();
        for q in -DEFAULT_MAP_RADIUS..=DEFAULT_MAP_RADIUS {
            let r_min = (-DEFAULT_MAP_RADIUS).max(-q - DEFAULT_MAP_RADIUS);
            let r_max = DEFAULT_MAP_RADIUS.min(-q + DEFAULT_MAP_RADIUS);
            for r in r_min..=r_max {
                tiles.push(MapTile {
                    q,
                    r,
                    terrain: MapTerrain::Water,
                });
            }
        }
        Self { tiles }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DemoMapMarkerKind {
    Player,
    Enemy,
    IslandTarget,
    ActionTarget,
    BombardTarget,
    AllianceTarget,
    PreviousMove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DemoMapMarker {
    pub q: i32,
    pub r: i32,
    pub kind: DemoMapMarkerKind,
}

#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct DemoMapMarkers {
    pub markers: Vec<DemoMapMarker>,
}

#[derive(Resource, Default)]
pub struct HexCellMap {
    pub cells: HashMap<IVec2, Entity>,
}

#[derive(Component)]
pub struct HexCell;

#[derive(Bundle)]
pub struct HexCellBundle {
    pub tag: HexCell,
    pub visibility: Visibility,
    pub cell_data: Cell,
    pub transform: Transform,
    pub mesh: Mesh3d,
    pub material: MeshMaterial3d<StandardMaterial>,
}

#[derive(Component)]
pub(super) struct DemoMapMarkerEntity;

#[derive(Resource, Default)]
pub(super) struct DemoMarkerAssets(
    HashMap<DemoMapMarkerKind, (Handle<Mesh>, Handle<StandardMaterial>)>,
);

pub fn create_hex_mesh() -> Mesh {
    // Center vertex
    let mut positions: Vec<Vec3> = vec![Vec3::new(0.0, 0.0, 0.0)];
    let mut uvs: Vec<Vec2> = vec![Vec2::splat(0.5)];

    for i in 0..6 {
        let angle = i as f32 * std::f32::consts::TAU / 6.0;

        let x = CELL_RAD * angle.cos();
        let z = CELL_RAD * angle.sin();

        positions.push(Vec3 { x, y: 0.0, z });
        uvs.push(Vec2::new(
            0.5 + x / (2.0 * CELL_RAD) * WATER_TEXTURE_SCALE,
            0.5 + z / (2.0 * CELL_RAD) * WATER_TEXTURE_SCALE,
        ));
    }

    let mut indices = Vec::new();

    indices.extend_from_slice(&[6, 2, 1]);

    indices.extend_from_slice(&[5, 2, 6]);

    indices.extend_from_slice(&[5, 3, 2]);

    indices.extend_from_slice(&[5, 4, 3]);

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
    .with_computed_normals()
}

pub fn spawn_hexcell(
    commands: &mut Commands,
    tile: MapTile,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
) -> Entity {
    let cell = Cell::new(tile.q, tile.r);
    commands
        .spawn(HexCellBundle {
            tag: HexCell,
            visibility: Visibility::Visible,
            cell_data: cell,
            transform: cell.get_transform(),
            mesh: Mesh3d(mesh),
            material: MeshMaterial3d(material),
        })
        .id()
}

pub fn cull_distant_hexes_maincam(
    camera_transform: Single<&GlobalTransform, With<MainCamera>>,
    mut hexes: Query<&mut Visibility, With<HexCell>>,
    hexcell_map: Res<HexCellMap>,
    mut prev_cam_axial: Local<IVec2>,
) {
    const TMP_LOS_MAX_RANGE: i32 = 20;
    let camera_pos = camera_transform.translation();
    let camera_hex_position = Cell::cart_to_axial_rounded_vec(camera_pos.x, camera_pos.z);
    let map = &hexcell_map.cells;

    let center_q = camera_hex_position.x;
    let center_r = camera_hex_position.y;
    let prev_q = prev_cam_axial.x;
    let prev_r = prev_cam_axial.y;
    let min_q = (prev_q.min(center_q)) - TMP_LOS_MAX_RANGE;
    let max_q = (prev_q.max(center_q)) + TMP_LOS_MAX_RANGE;
    let min_r = (prev_r.min(center_r)) - TMP_LOS_MAX_RANGE;
    let max_r = (prev_r.max(center_r)) + TMP_LOS_MAX_RANGE;

    for q in min_q..=max_q {
        for r in min_r..=max_r {
            let dist_q_current = q - center_q;
            let dist_r_current = r - center_r;

            let dist_q_prev = q - prev_q;
            let dist_r_prev = r - prev_r;

            let current_distance = (dist_q_current.abs()
                + dist_r_current.abs()
                + (dist_q_current + dist_r_current).abs())
                / 2;

            let prev_distance =
                (dist_q_prev.abs() + dist_r_prev.abs() + (dist_q_prev + dist_r_prev).abs()) / 2;

            if current_distance > TMP_LOS_MAX_RANGE && prev_distance > TMP_LOS_MAX_RANGE {
                continue;
            }

            let Some(&entity) = map.get(&IVec2 { x: q, y: r }) else {
                continue;
            };

            if let Ok(mut visibility) = hexes.get_mut(entity) {
                *visibility = if current_distance <= TMP_LOS_MAX_RANGE {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };
            }
        }
    }

    *prev_cam_axial = camera_hex_position;
}

pub fn cull_distant_hexes_centertarget(
    target_transform: Single<&GlobalTransform, With<CenterTarget>>,
    mut hexes: Query<&mut Visibility, With<HexCell>>,
    hexcell_map: Res<HexCellMap>,
    mut prev_cam_axial: Local<IVec2>,
) {
    const TMP_LOS_MAX_RANGE: i32 = 20;
    let target_pos = target_transform.translation();
    let target_hex_position = Cell::cart_to_axial_rounded_vec(target_pos.x, target_pos.z);
    let map = &hexcell_map.cells;

    let center_q = target_hex_position.x;
    let center_r = target_hex_position.y;
    let prev_q = prev_cam_axial.x;
    let prev_r = prev_cam_axial.y;
    let min_q = (prev_q.min(center_q)) - TMP_LOS_MAX_RANGE;
    let max_q = (prev_q.max(center_q)) + TMP_LOS_MAX_RANGE;
    let min_r = (prev_r.min(center_r)) - TMP_LOS_MAX_RANGE;
    let max_r = (prev_r.max(center_r)) + TMP_LOS_MAX_RANGE;

    for q in min_q..=max_q {
        for r in min_r..=max_r {
            let dist_q_current = q - center_q;
            let dist_r_current = r - center_r;

            let dist_q_prev = q - prev_q;
            let dist_r_prev = r - prev_r;

            let current_distance = (dist_q_current.abs()
                + dist_r_current.abs()
                + (dist_q_current + dist_r_current).abs())
                / 2;

            let prev_distance =
                (dist_q_prev.abs() + dist_r_prev.abs() + (dist_q_prev + dist_r_prev).abs()) / 2;

            if current_distance > TMP_LOS_MAX_RANGE && prev_distance > TMP_LOS_MAX_RANGE {
                continue;
            }

            let Some(&entity) = map.get(&IVec2 { x: q, y: r }) else {
                continue;
            };

            if let Ok(mut visibility) = hexes.get_mut(entity) {
                *visibility = if current_distance <= TMP_LOS_MAX_RANGE {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };
            }
        }
    }

    *prev_cam_axial = target_hex_position;
}

pub fn spawn_hexgrid(
    mut commands: Commands,
    mut hex_map: ResMut<HexCellMap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
    map: Res<CartographerMap>,
) {
    let terrain_textures = [
        asset_server.load("texture/water.png"),
        asset_server.load("texture/cliff.png"),
        asset_server.load("texture/terrain.png"),
        asset_server.load("texture/scogli.png"),
    ];
    spawn_map_tiles(
        &mut commands,
        &mut hex_map,
        &mut meshes,
        &mut materials,
        &terrain_textures,
        &map,
    );
}

fn spawn_map_tiles(
    commands: &mut Commands,
    hex_map: &mut HexCellMap,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    terrain_textures: &[Handle<Image>],
    map: &CartographerMap,
) {
    let mesh = meshes.add(create_hex_mesh());
    let terrain_materials = terrain_textures
        .iter()
        .map(|texture| {
            materials.add(StandardMaterial {
                base_color_texture: Some(texture.clone()),
                alpha_mode: AlphaMode::Blend,
                metallic: 0.0,
                perceptual_roughness: 1.0,
                reflectance: 0.0,
                ..default()
            })
        })
        .collect::<Vec<_>>();

    for tile in &map.tiles {
        let position = IVec2::new(tile.q, tile.r);
        let material_index = match tile.terrain {
            MapTerrain::Water => 0,
            MapTerrain::Cliff => 1,
            MapTerrain::Island => 2,
            MapTerrain::Rock => 3,
        };
        let entity = spawn_hexcell(
            commands,
            *tile,
            mesh.clone(),
            terrain_materials[material_index].clone(),
        );
        hex_map.cells.insert(position, entity);
    }
}

pub(super) fn rebuild_hexgrid(
    mut commands: Commands,
    map: Res<CartographerMap>,
    mut hex_map: ResMut<HexCellMap>,
    hexes: Query<Entity, With<HexCell>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
    mut previous_map: Local<Option<CartographerMap>>,
) {
    if previous_map.is_none() {
        *previous_map = Some(map.clone());
        return;
    }
    if previous_map.as_ref() == Some(&*map) {
        return;
    }

    for entity in &hexes {
        commands.entity(entity).despawn();
    }
    hex_map.cells.clear();
    let terrain_textures = [
        asset_server.load("texture/water.png"),
        asset_server.load("texture/cliff.png"),
        asset_server.load("texture/terrain.png"),
        asset_server.load("texture/scogli.png"),
    ];
    spawn_map_tiles(
        &mut commands,
        &mut hex_map,
        &mut meshes,
        &mut materials,
        &terrain_textures,
        &map,
    );
    *previous_map = Some(map.clone());
}

pub(super) fn sync_demo_markers(
    mut commands: Commands,
    markers: Res<DemoMapMarkers>,
    existing: Query<Entity, With<DemoMapMarkerEntity>>,
    marker_assets: Res<DemoMarkerAssets>,
    mut previous_markers: Local<Option<Vec<DemoMapMarker>>>,
) {
    if previous_markers.as_ref() == Some(&markers.markers) {
        return;
    }

    for entity in &existing {
        commands.entity(entity).despawn();
    }

    for marker in &markers.markers {
        let Some((mesh, material)) = marker_assets.0.get(&marker.kind) else {
            continue;
        };
        let cell = Cell::new(marker.q, marker.r);
        let mut transform = cell.get_transform();
        transform.translation.y = marker_height(marker.kind);
        commands.spawn((
            DemoMapMarkerEntity,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            transform,
        ));
    }

    *previous_markers = Some(markers.markers.clone());
}

pub(super) fn prepare_demo_marker_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let kinds = [
        DemoMapMarkerKind::Player,
        DemoMapMarkerKind::Enemy,
        DemoMapMarkerKind::IslandTarget,
        DemoMapMarkerKind::ActionTarget,
        DemoMapMarkerKind::BombardTarget,
        DemoMapMarkerKind::AllianceTarget,
        DemoMapMarkerKind::PreviousMove,
    ];
    let assets = kinds
        .into_iter()
        .map(|kind| {
            let (mesh, color) = marker_shape_and_color(kind);
            (
                kind,
                (
                    meshes.add(mesh),
                    materials.add(StandardMaterial {
                        base_color: color,
                        unlit: true,
                        ..default()
                    }),
                ),
            )
        })
        .collect();
    commands.insert_resource(DemoMarkerAssets(assets));
}

fn marker_shape_and_color(kind: DemoMapMarkerKind) -> (Mesh, Color) {
    match kind {
        DemoMapMarkerKind::Player => (
            Mesh::from(Cuboid::new(3.0, 2.5, 7.0)),
            Color::srgb(0.68, 0.25, 0.95),
        ),
        DemoMapMarkerKind::Enemy => (
            Mesh::from(Cuboid::new(3.0, 2.5, 7.0)),
            Color::srgb(0.9, 0.15, 0.12),
        ),
        DemoMapMarkerKind::IslandTarget => (
            Mesh::from(Cylinder::new(5.0, 1.2)),
            Color::srgb(1.0, 0.75, 0.1),
        ),
        DemoMapMarkerKind::ActionTarget => {
            (Mesh::from(Sphere::new(2.5)), Color::srgb(1.0, 0.5, 0.05))
        }
        DemoMapMarkerKind::BombardTarget => (
            Mesh::from(Cuboid::new(4.0, 4.0, 4.0)),
            Color::srgb(1.0, 0.15, 0.12),
        ),
        DemoMapMarkerKind::AllianceTarget => (
            Mesh::from(Cylinder::new(4.0, 1.5)),
            Color::srgb(0.68, 0.25, 0.95),
        ),
        DemoMapMarkerKind::PreviousMove => {
            (Mesh::from(Sphere::new(2.5)), Color::srgb(0.95, 0.2, 0.85))
        }
    }
}

fn marker_height(kind: DemoMapMarkerKind) -> f32 {
    match kind {
        DemoMapMarkerKind::Player | DemoMapMarkerKind::Enemy => 3.0,
        DemoMapMarkerKind::IslandTarget | DemoMapMarkerKind::AllianceTarget => 0.8,
        DemoMapMarkerKind::ActionTarget => 4.0,
        DemoMapMarkerKind::BombardTarget => 8.0,
        DemoMapMarkerKind::PreviousMove => 3.0,
    }
}
