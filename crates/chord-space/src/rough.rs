//! Roughness mode: the roughness landscape over voice space, with one voice
//! held at middle C. It has its own state and entities; the Chords systems
//! do not run while it is on screen. See `docs/roughness-design.md`.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use chord_math::roughness::{self, Field, Timbre, Well};
use chord_math::theory;

use crate::path::ProgressionState;
use crate::points::Palette;
use crate::state::{ChordPoint, Mode, ViewState};

/// Most voices this mode shows.
pub const MAX_VOICES: usize = 4;
const GUIDE_COLOUR: Color = Color::srgba(0.55, 0.60, 0.66, 0.55);
const CURVE_COLOUR: Color = Color::srgb(0.93, 0.91, 0.85);
/// Height of the 2-voice curve and the 3-voice surface, in scene units.
const CURVE_HEIGHT: f32 = 6.0;
const SURFACE_HEIGHT: f32 = 5.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TimbreKind {
    Harmonic,
    Odd,
    Stretched,
}

/// A 12-note chord inside the region.
pub struct ChordDot {
    pub pitches: Vec<i32>,
    pub value: f64,
    pub position: Vec3,
}

#[derive(Resource)]
pub struct RoughState {
    pub kind: TimbreKind,
    pub partials: usize,
    pub rolloff: f64,
    /// Size of the stretched timbre's octave; 2.0 is the plain series.
    pub octave: f64,
    /// 4 voices: the share of grid points drawn, smoothest first (0 to 1).
    pub level: f32,
    pub hide_doublings: bool,
    pub cut: f32,
    pub field: Option<Field>,
    pub wells: Vec<Well>,
    pub chords: Vec<ChordDot>,
    /// 2 voices: the curve, ready to draw.
    pub curve: Vec<Vec3>,
    pub selected: Option<usize>,
    /// Said once when the mode had to change the voice count.
    pub notice: Option<String>,
    /// The field must be recomputed (timbre or voice count changed).
    pub dirty: bool,
    /// The 4-voice cloud must be redrawn (level changed).
    pub restyle: bool,
    built_n: usize,
}

impl RoughState {
    pub fn new(kind: &str, partials: Option<usize>, level: Option<f32>) -> Self {
        Self {
            kind: match kind {
                "odd" => TimbreKind::Odd,
                "stretched" => TimbreKind::Stretched,
                _ => TimbreKind::Harmonic,
            },
            partials: partials.unwrap_or(7).clamp(1, 12),
            rolloff: 0.88,
            octave: 2.1,
            level: level.unwrap_or(0.10).clamp(0.0, 1.0),
            hide_doublings: true,
            cut: 0.15,
            field: None,
            wells: Vec::new(),
            chords: Vec::new(),
            curve: Vec::new(),
            selected: None,
            notice: None,
            dirty: true,
            restyle: true,
            built_n: 0,
        }
    }

    pub fn timbre(&self) -> Timbre {
        match self.kind {
            TimbreKind::Harmonic => Timbre::harmonic(self.partials, self.rolloff),
            TimbreKind::Odd => Timbre::odd(self.partials, self.rolloff),
            TimbreKind::Stretched => Timbre::stretched(self.partials, self.rolloff, self.octave),
        }
    }
}

/// Everything this mode spawns, so leaving it can clear the scene.
#[derive(Component)]
pub struct RoughEntity;

/// The generated field mesh (3-voice surface or 4-voice cloud).
#[derive(Component)]
pub struct RoughCloud;

/// A 12-note chord dot; the index is into `RoughState::chords`.
#[derive(Component)]
pub struct RoughChord(pub usize);

/// Grid spacing in semitones for each voice count.
fn grid_step(n: usize) -> f64 {
    match n {
        2 => 0.01,
        3 => 0.05,
        _ => 0.125,
    }
}

/// Where a point of the region sits in the scene. `semis` are the free
/// voices in rising order; `value` is the normalised roughness, used as
/// height for 2 and 3 voices. One scene unit is one semitone of movement of
/// one voice. Everything drawn or picked in this mode goes through here.
pub fn position(n: usize, semis: &[f64], value: f32) -> Vec3 {
    let s = |i: usize| semis.get(i).copied().unwrap_or(0.0) as f32;
    match n {
        2 => Vec3::new(s(0) - 6.0, value * CURVE_HEIGHT - CURVE_HEIGHT / 2.0, 0.0),
        3 => Vec3::new(s(0) - 4.0, value * SURFACE_HEIGHT - SURFACE_HEIGHT / 2.0, 8.0 - s(1)),
        _ => Vec3::new(s(0) - 3.0, s(2) - 9.0, 6.0 - s(1)),
    }
}

/// Dark blue (smooth) through teal to yellow (rough), as linear RGBA.
fn ramp(t: f32) -> [f32; 4] {
    const STOPS: [[f32; 3]; 3] = [[0.05, 0.12, 0.38], [0.20, 0.55, 0.60], [0.98, 0.88, 0.25]];
    let t = t.clamp(0.0, 1.0) * 2.0;
    let (a, b, f) = if t < 1.0 { (STOPS[0], STOPS[1], t) } else { (STOPS[1], STOPS[2], t - 1.0) };
    let mix = |i: usize| a[i] + (b[i] - a[i]) * f;
    Color::srgb(mix(0), mix(1), mix(2)).to_linear().to_f32_array()
}

fn mesh_from(positions: Vec<[f32; 3]>, colours: Vec<[f32; 4]>, indices: Vec<u32>) -> Mesh {
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
        .with_inserted_indices(Indices::U32(indices))
}

/// 3 voices: the field as a surface over the two free voices.
fn surface_mesh(field: &Field) -> Mesh {
    let size = field.size;
    let mut index_of = vec![u32::MAX; size * size];
    let mut positions = Vec::with_capacity(field.samples.len());
    let mut colours = Vec::with_capacity(field.samples.len());
    for (k, sample) in field.samples.iter().enumerate() {
        let (i, j) = (sample.at[0] as usize, sample.at[1] as usize);
        index_of[i * size + j] = k as u32;
        let v = field.normalised(sample.value as f64);
        let semis = [i as f64 * field.step, j as f64 * field.step];
        positions.push(position(3, &semis, v).to_array());
        colours.push(ramp(v));
    }
    let at = |i: usize, j: usize| index_of[i * size + j];
    // Shade by slope, as if lit from one side, so the relief reads without
    // real lighting changing the colours.
    for (k, sample) in field.samples.iter().enumerate() {
        let (i, j) = (sample.at[0] as usize, sample.at[1] as usize);
        let here = field.normalised(sample.value as f64);
        let other = |i: usize, j: usize| {
            if i <= j && j < size {
                field.normalised(field.samples[at(i, j) as usize].value as f64)
            } else {
                here
            }
        };
        let slope = (other(i + 1, j) - here) + (other(i, j + 1) - here);
        let shade = (1.0 - slope * 14.0).clamp(0.5, 1.4);
        for c in &mut colours[k][..3] {
            *c *= shade;
        }
    }
    let mut indices = Vec::new();
    for i in 0..size - 1 {
        for j in i..size - 1 {
            // Upper triangle of the cell always lies in the wedge (i <= j).
            indices.extend([at(i, j), at(i, j + 1), at(i + 1, j + 1)]);
            if i + 1 <= j {
                indices.extend([at(i, j), at(i + 1, j + 1), at(i + 1, j)]);
            }
        }
    }
    mesh_from(positions, colours, indices)
}

/// True when two voices of a grid sample are at the same pitch or exactly an
/// octave apart (the held voice is index 0).
fn sample_doubles(at: &[u16; 3], top: u16) -> bool {
    let voices = [0, at[0], at[1], at[2]];
    (0..4).any(|a| (a + 1..4).any(|b| voices[a] == voices[b] || voices[b] - voices[a] == top))
}

/// 4 voices: one small octahedron for each of the smoothest samples, `share`
/// of them (0 to 1).
fn cloud_mesh(field: &Field, share: f32, hide_doublings: bool) -> Mesh {
    const CORNERS: [[f32; 3]; 6] = [
        [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0],
    ];
    const FACES: [[u32; 3]; 8] = [
        [0, 2, 4], [2, 1, 4], [1, 3, 4], [3, 0, 4],
        [2, 0, 5], [1, 2, 5], [3, 1, 5], [0, 3, 5],
    ];
    let radius = field.step as f32 * 0.46;
    let top = (field.size - 1) as u16;
    let mut shown: Vec<&roughness::Sample> = field
        .samples
        .iter()
        .filter(|s| !(hide_doublings && sample_doubles(&s.at, top)))
        .collect();
    shown.sort_by(|a, b| a.value.total_cmp(&b.value));
    shown.truncate((shown.len() as f32 * share.clamp(0.0, 1.0)).round() as usize);
    let low = shown.first().map_or(0.0, |s| s.value);
    let high = shown.last().map_or(0.0, |s| s.value);
    let mut positions = Vec::new();
    let mut colours = Vec::new();
    let mut indices = Vec::new();
    for sample in shown {
        let semis = sample.at.map(|a| a as f64 * field.step);
        let centre = position(4, &semis, 0.0);
        // Colour runs from the smoothest point drawn to the roughest drawn.
        let base = ramp(if high > low { (sample.value - low) / (high - low) } else { 0.0 });
        let first = positions.len() as u32;
        for (k, corner) in CORNERS.iter().enumerate() {
            positions.push((centre + Vec3::from_array(*corner) * radius).to_array());
            // Shade the corners a little so each dot reads as a solid.
            let shade = [1.0, 0.72, 1.12, 0.6, 0.9, 0.8][k];
            colours.push([base[0] * shade, base[1] * shade, base[2] * shade, 1.0]);
        }
        for face in FACES {
            indices.extend(face.map(|c| first + c));
        }
    }
    mesh_from(positions, colours, indices)
}

/// The 12-note chords inside the region: lowest note middle C, the rest in
/// rising order up to the C above.
fn chord_dots(field: &Field) -> Vec<ChordDot> {
    let n = field.n;
    let per_semitone = (1.0 / field.step).round() as usize;
    let mut dots = Vec::new();
    let mut free = vec![0usize; n - 1];
    loop {
        let grid: Vec<usize> = free.iter().map(|s| s * per_semitone).collect();
        let value = field.value_at(&grid);
        let semis: Vec<f64> = free.iter().map(|s| *s as f64).collect();
        let pitches: Vec<i32> =
            std::iter::once(60).chain(free.iter().map(|s| 60 + *s as i32)).collect();
        dots.push(ChordDot { pitches, value, position: position(n, &semis, field.normalised(value)) });
        // Next rising combination.
        let mut k = free.len();
        loop {
            if k == 0 {
                return dots;
            }
            k -= 1;
            if free[k] < 12 {
                free[k] += 1;
                let value = free[k];
                for later in &mut free[k + 1..] {
                    *later = value;
                }
                break;
            }
        }
    }
}

/// React to the mode changing: clear the other mode's entities and make the
/// mode entered rebuild itself.
pub fn switch_mode(
    mut view: ResMut<ViewState>,
    mut rough: ResMut<RoughState>,
    mut progression: ResMut<ProgressionState>,
    mut last: Local<Option<Mode>>,
    chord_points: Query<Entity, With<ChordPoint>>,
    rough_entities: Query<Entity, With<RoughEntity>>,
    mut commands: Commands,
) {
    if *last == Some(view.mode) {
        return;
    }
    let first_frame = last.is_none();
    *last = Some(view.mode);
    view.selected = None;
    view.needs_reframe = true;
    progression.playing = None;
    match view.mode {
        Mode::Roughness => {
            for entity in &chord_points {
                commands.entity(entity).despawn();
            }
            if view.n > MAX_VOICES {
                rough.notice = Some(format!(
                    "Roughness shows up to {MAX_VOICES} voices; switched from {} to {MAX_VOICES}.",
                    view.n
                ));
                view.set_voices(MAX_VOICES);
            } else {
                rough.notice = None;
            }
            // The Chords points are gone either way; rebuild them on return.
            view.needs_rebuild = true;
            rough.dirty = true;
        }
        Mode::Chords => {
            for entity in &rough_entities {
                commands.entity(entity).despawn();
            }
            rough.field = None;
            if !first_frame {
                view.needs_rebuild = true;
            }
        }
    }
}

/// Recompute the field and respawn what shows it.
pub fn rebuild(
    mut view: ResMut<ViewState>,
    mut rough: ResMut<RoughState>,
    palette: Res<Palette>,
    existing: Query<Entity, With<RoughEntity>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    let n = view.n.clamp(2, MAX_VOICES);
    if rough.built_n != n {
        rough.dirty = true;
        view.needs_reframe = true;
    }
    if !rough.dirty {
        return;
    }
    rough.dirty = false;
    rough.restyle = true;
    rough.built_n = n;
    rough.selected = None;
    for entity in &existing {
        commands.entity(entity).despawn();
    }

    let timbre = rough.timbre();
    let field = roughness::field(&timbre, n, grid_step(n));
    rough.chords = chord_dots(&field);
    rough.curve = if n == 2 {
        field
            .samples
            .iter()
            .map(|s| {
                let semis = [s.at[0] as f64 * field.step];
                position(2, &semis, field.normalised(s.value as f64))
            })
            .collect()
    } else {
        Vec::new()
    };

    if n == 3 {
        commands.spawn((
            RoughEntity,
            RoughCloud,
            Mesh3d(meshes.add(surface_mesh(&field))),
            MeshMaterial3d(field_material(&mut materials)),
        ));
    }
    let lift = if n == 3 { Vec3::Y * 0.06 } else { Vec3::ZERO };
    for (index, dot) in rough.chords.iter().enumerate() {
        let kind = theory::classify(&dot.pitches).map(|c| c.type_index);
        let radius = match (kind, n) {
            (Some(_), _) => 0.17,
            (None, 2) => 0.10,
            (None, 3) => 0.07,
            (None, _) => 0.05,
        };
        commands.spawn((
            RoughEntity,
            RoughChord(index),
            Mesh3d(palette.mesh()),
            MeshMaterial3d(palette.material(kind)),
            Transform::from_translation(dot.position + lift).with_scale(Vec3::splat(radius)),
        ));
    }
    rough.field = Some(field);
}

fn field_material(materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    })
}

/// 4 voices: redraw the cloud when the level or the field changed.
pub fn apply_level(
    mut rough: ResMut<RoughState>,
    cloud: Query<Entity, With<RoughCloud>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    if !rough.restyle {
        return;
    }
    rough.restyle = false;
    let Some(field) = rough.field.as_ref().filter(|f| f.n == 4) else { return };
    for entity in &cloud {
        commands.entity(entity).despawn();
    }
    commands.spawn((
        RoughEntity,
        RoughCloud,
        Mesh3d(meshes.add(cloud_mesh(field, rough.level, rough.hide_doublings))),
        MeshMaterial3d(field_material(&mut materials)),
    ));
}

/// Outline of the region and, for 2 voices, the curve itself.
pub fn draw(rough: Res<RoughState>, mut gizmos: Gizmos) {
    let Some(field) = rough.field.as_ref() else { return };
    let n = field.n;
    let corner = |semis: &[f64]| position(n, semis, 0.0);
    match n {
        2 => {
            gizmos.linestrip(rough.curve.iter().copied(), CURVE_COLOUR);
            gizmos.line(corner(&[0.0]), corner(&[12.0]), GUIDE_COLOUR);
            for semitone in 0..=12 {
                let foot = corner(&[semitone as f64]);
                gizmos.line(foot, foot - Vec3::Y * 0.18, GUIDE_COLOUR);
            }
        }
        3 => {
            let corners = [corner(&[0.0, 0.0]), corner(&[0.0, 12.0]), corner(&[12.0, 12.0])];
            for k in 0..3 {
                gizmos.line(corners[k], corners[(k + 1) % 3], GUIDE_COLOUR);
            }
        }
        _ => {
            let corners = [
                corner(&[0.0, 0.0, 0.0]),
                corner(&[0.0, 0.0, 12.0]),
                corner(&[0.0, 12.0, 12.0]),
                corner(&[12.0, 12.0, 12.0]),
            ];
            for a in 0..4 {
                for b in a + 1..4 {
                    gizmos.line(corners[a], corners[b], GUIDE_COLOUR);
                }
            }
        }
    }
}
