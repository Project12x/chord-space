//! Point entities: one small sphere per chord, shared mesh, one material per
//! colour so Bevy can batch them.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use chord_math::{space, theory};

use crate::audio::{Play, PlayQueue};
use crate::state::{ChordPoint, ColourBy, PointData, Points, UiHover, ViewState, to_vec3};

const NAMED_RADIUS: f32 = 0.17;
const PLAIN_RADIUS: f32 = 0.05;
const PLAIN_COLOUR: [f32; 3] = [0.42, 0.45, 0.50];
const DIM: f32 = 0.16;
/// Seconds for the raw/folded animation.
const FOLD_SECONDS: f32 = 1.2;
/// How close (in pixels) a click must be to a point to pick it.
const PICK_PIXELS: f32 = 14.0;

/// [normal, dimmed] material pair.
type Pair = [Handle<StandardMaterial>; 2];

#[derive(Resource)]
pub struct Palette {
    mesh: Handle<Mesh>,
    types: Vec<Pair>,
    plain: Pair,
    hues: Vec<Pair>,
}

impl Palette {
    /// The shared unit sphere.
    pub fn mesh(&self) -> Handle<Mesh> {
        self.mesh.clone()
    }

    /// Material for a chord type, or the plain one for unnamed chords.
    pub fn material(&self, type_index: Option<usize>) -> Handle<StandardMaterial> {
        match type_index.and_then(|i| self.types.get(i)) {
            Some(pair) => pair[0].clone(),
            None => self.plain[0].clone(),
        }
    }
}

/// Colour for a transposition slice: 12 evenly spaced hues.
pub fn hue_colour(sum_class: u8) -> Color {
    Color::hsl(sum_class as f32 * 30.0, 0.75, 0.6)
}

pub fn setup_palette(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut pair = |colour: Color| -> Pair {
        let linear = colour.to_linear();
        let dimmed = Color::linear_rgb(linear.red * DIM, linear.green * DIM, linear.blue * DIM);
        [colour, dimmed].map(|base_color| {
            materials.add(StandardMaterial { base_color, unlit: true, ..default() })
        })
    };
    let rgb = |c: [f32; 3]| Color::srgb(c[0], c[1], c[2]);
    let palette = Palette {
        types: theory::TYPES.iter().map(|t| pair(rgb(t.colour))).collect(),
        plain: pair(rgb(PLAIN_COLOUR)),
        hues: (0..12).map(|i| pair(hue_colour(i))).collect(),
        mesh: meshes.add(Sphere::new(1.0).mesh().ico(1).expect("valid sphere")),
    };
    commands.insert_resource(palette);
}

pub fn rebuild_points(
    mut view: ResMut<ViewState>,
    mut points: ResMut<Points>,
    palette: Res<Palette>,
    existing: Query<Entity, With<ChordPoint>>,
    mut commands: Commands,
) {
    if !view.needs_rebuild {
        return;
    }
    view.needs_rebuild = false;
    view.needs_reproject = true;
    view.needs_restyle = true;
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    points.data = space::enumerate(view.n).into_iter().map(PointData::new).collect();
    let batch: Vec<_> = (0..points.data.len())
        .map(|i| {
            (
                ChordPoint(i),
                Mesh3d(palette.mesh.clone()),
                MeshMaterial3d(palette.plain[0].clone()),
                Transform::from_scale(Vec3::splat(PLAIN_RADIUS)),
            )
        })
        .collect();
    commands.spawn_batch(batch);
}

pub fn tumble(mut view: ResMut<ViewState>, time: Res<Time>) {
    if !view.tumble || view.angles.is_empty() {
        return;
    }
    let dt = time.delta_secs_f64();
    // Different rates per plane so the motion doesn't repeat quickly.
    for (i, angle) in view.angles.iter_mut().enumerate() {
        *angle = (*angle + dt * (0.23 + 0.07 * i as f64)).rem_euclid(std::f64::consts::TAU);
    }
    view.needs_reproject = true;
}

pub fn reproject(mut view: ResMut<ViewState>, mut points: ResMut<Points>) {
    if !view.needs_reproject {
        return;
    }
    view.needs_reproject = false;
    for point in &mut points.data {
        point.raw = to_vec3(space::project(&point.raw_coords, &view.angles));
        point.folded = to_vec3(space::project(&point.folded_coords, &view.angles));
    }
}

pub fn animate_fold(mut view: ResMut<ViewState>, time: Res<Time>) {
    let target = if view.folded { 1.0 } else { 0.0 };
    if view.fold_t != target {
        let step = time.delta_secs() / FOLD_SECONDS;
        view.fold_t = if target > view.fold_t {
            (view.fold_t + step).min(1.0)
        } else {
            (view.fold_t - step).max(0.0)
        };
    }
}

pub fn place_points(
    view: Res<ViewState>,
    points: Res<Points>,
    mut query: Query<(&ChordPoint, &mut Transform)>,
) {
    let t = view.eased_fold();
    for (point, mut transform) in &mut query {
        if let Some(data) = points.data.get(point.0) {
            let position = data.position(t);
            if transform.translation != position {
                transform.translation = position;
            }
        }
    }
}

pub fn restyle(
    mut view: ResMut<ViewState>,
    points: Res<Points>,
    palette: Res<Palette>,
    mut query: Query<(&ChordPoint, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    // Safeguard: never clear the flag before the points exist.
    if !view.needs_restyle || (query.is_empty() && !points.data.is_empty()) {
        return;
    }
    view.needs_restyle = false;
    for (point, mut transform, mut material) in &mut query {
        let Some(data) = points.data.get(point.0) else { continue };
        let dimmed = view.slice.is_some_and(|s| s != data.sum_class);
        let pair = match (view.colour_by, data.type_index) {
            (ColourBy::Transposition, _) => &palette.hues[data.sum_class as usize],
            (ColourBy::Type, Some(index)) => &palette.types[index],
            (ColourBy::Type, None) => &palette.plain,
        };
        material.0 = pair[dimmed as usize].clone();
        // Two-note chords have no named types; draw them all at a readable size.
        let radius = match data.type_index {
            Some(_) => NAMED_RADIUS,
            None if view.n == 2 => NAMED_RADIUS * 0.6,
            None => PLAIN_RADIUS,
        };
        transform.scale = Vec3::splat(if dimmed { radius * 0.6 } else { radius });
    }
}

/// Click (press and release without dragging) selects the nearest point
/// under the cursor and plays it.
pub fn pick(
    mut view: ResMut<ViewState>,
    points: Res<Points>,
    hover: Res<UiHover>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform)>,
    mut pressed_at: Local<Option<Vec2>>,
    mut queue: ResMut<PlayQueue>,
) {
    let Some(cursor) = window.cursor_position() else { return };
    if buttons.just_pressed(MouseButton::Left) {
        *pressed_at = (!hover.0).then_some(cursor);
    }
    if !buttons.just_released(MouseButton::Left) {
        return;
    }
    let Some(start) = pressed_at.take() else { return };
    if start.distance(cursor) > 4.0 || hover.0 || !view.settled() {
        return;
    }

    let (camera, camera_transform) = *camera;
    let mut best: Option<(usize, f32)> = None;
    for (index, data) in points.data.iter().enumerate() {
        if view.slice.is_some_and(|s| s != data.sum_class) {
            continue;
        }
        let Ok(screen) = camera.world_to_viewport(camera_transform, data.position(view.eased_fold()))
        else {
            continue;
        };
        let pixels = screen.distance(cursor);
        if pixels > PICK_PIXELS {
            continue;
        }
        // Named chords win over the small unnamed points around them.
        let score = if data.type_index.is_some() { pixels } else { pixels + PICK_PIXELS };
        if best.is_none_or(|(_, s)| score < s) {
            best = Some((index, score));
        }
    }
    if let Some((index, _)) = best {
        view.selected = Some(index);
        queue.0.push(Play::plain(
            crate::state::sounding_pitches(&points.data[index].pitches, view.folded),
            1.4,
        ));
    }
}
