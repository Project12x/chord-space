//! Roughness mode: the roughness landscape over voice space, with one voice
//! held at middle C. It has its own state and entities; the Chords systems
//! do not run while it is on screen. See `docs/roughness-design.md`.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use chord_math::harmonicity::{Harmonicity, mix_curves, mixed_wells};
use chord_math::roughness::{self, Dip, Field, Timbre, Well, mixed_cost};
use chord_math::scale::{self, Match, Stage};
use chord_math::theory;

use crate::audio::{Play, PlayQueue};
use crate::path::ProgressionState;
use crate::points::Palette;
use crate::state::{ChordPoint, Mode, UiHover, ViewState};

/// Most voices this mode shows.
pub const MAX_VOICES: usize = 4;
const GUIDE_COLOUR: Color = Color::srgba(0.55, 0.60, 0.66, 0.55);
const CURVE_COLOUR: Color = Color::srgb(0.93, 0.91, 0.85);
/// Height of the 2-voice curve and the 3-voice surface, in scene units.
const CURVE_HEIGHT: f32 = 6.0;
const SURFACE_HEIGHT: f32 = 5.0;
/// Not used by the roughness ramp or by any chord type.
const WELL_COLOUR: Color = Color::srgb(1.0, 0.30, 0.72);
const NAMED_COLOUR: Color = Color::srgb(0.96, 0.96, 0.92);
/// Wells slid off the grid to their exact place; the rest stay on the grid.
const REFINED_WELLS: usize = 240;
/// Most well markers drawn at once, smoothest first.
const MAX_WELL_MARKERS: usize = 60;
/// How close (in pixels) a click must be to pick something.
const PICK_PIXELS: f32 = 14.0;
/// Seconds a picked chord sounds.
const PICK_SECONDS: f32 = 1.8;

/// Seconds between the notes of the scale when it is played.
const SCALE_STEP_SECONDS: f32 = 0.4;
/// Points along the probe curve.
const PROBE_STEPS: usize = 2400;
/// Most chords the dip count is taken over.
pub const MAX_STAGES: usize = 8;
/// How close, in cents, a found note must be to a named scale's note.
pub const MATCH_CENTS: f64 = 15.0;

/// The scale strip: the chords typed in the box sounding together, and the
/// roughness one more voice would feel against them across an octave.
#[derive(Default)]
pub struct Strip {
    /// The stacked notes, in semitones above middle C.
    pub notes: Vec<f64>,
    pub curve: Vec<(f64, f64)>,
    pub dips: Vec<Dip>,
    pub errors: Vec<String>,
    /// The dip counts after the first chord, the first two, and so on.
    pub stages: Vec<Stage>,
    /// The depth cut the stages were counted with.
    pub stages_cut: f32,
    /// How many chords were typed; the count covers the first few only.
    pub chords: usize,
}

/// The scale being played, one note at a time.
pub struct ScalePlayback {
    pub pitches: Vec<f64>,
    pub index: usize,
    pub timer: Timer,
}

/// What is selected in this mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Picked {
    /// Index into `RoughState::wells`.
    Well(usize),
    /// Index into `RoughState::chords`.
    Chord(usize),
    /// Index into `RoughState::named`.
    Named(usize),
}

/// A named chord placed on the landscape.
pub struct NamedDot {
    pub name: &'static str,
    /// The free voices, in semitones above the held voice.
    pub semis: Vec<f64>,
    /// Roughness as a share of its range in the region (low is smooth).
    pub rough_share: f32,
    /// Harmonicity as a share of its range in the region (high is harmonic).
    pub harm_share: f32,
    pub position: Vec3,
    /// Total voice movement, in semitones, to the nearest well.
    pub to_well: Option<f64>,
}

/// A named chord this close to a well (semitones of movement) is in it.
pub const IN_WELL: f64 = 0.05;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TimbreKind {
    Harmonic,
    Odd,
    Stretched,
}

/// A 12-note chord inside the region.
pub struct ChordDot {
    pub pitches: Vec<i32>,
    pub rough_share: f32,
    pub harm_share: f32,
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
    /// The measure: 0 is roughness alone, 1 harmonicity alone, between is
    /// this program's own mix of the two.
    pub blend: f32,
    /// Where the blend slider sits. It becomes `blend` when it is let go,
    /// so nothing is recomputed on every frame of a drag.
    pub blend_slider: f32,
    /// The depth cut the dip counts use: `cut` once the slider is let go.
    pub cut_applied: f32,
    /// What the last "Save scale" did, shown under the strip.
    pub saved: Option<String>,
    /// The field on show: the mix of the two below.
    pub field: Option<Field>,
    rough_field: Option<Field>,
    harm_field: Option<Field>,
    harmonicity: Option<Harmonicity>,
    pub wells: Vec<Well>,
    /// Scene position of each well.
    pub well_positions: Vec<Vec3>,
    pub chords: Vec<ChordDot>,
    pub named: Vec<NamedDot>,
    /// 2 voices: the curve, ready to draw.
    pub curve: Vec<Vec3>,
    pub selected: Option<Picked>,
    pub strip: Strip,
    /// The text and timbre the strip was last computed for.
    strip_for: Option<(String, Timbre, f32)>,
    pub scale_playback: Option<ScalePlayback>,
    /// Said once when the mode had to change the voice count.
    pub notice: Option<String>,
    /// The field must be recomputed (timbre or voice count changed).
    pub dirty: bool,
    /// The two measures must be mixed again (blend changed).
    pub remix: bool,
    /// The 4-voice cloud must be redrawn (level changed).
    pub restyle: bool,
    /// The well markers must be respawned.
    pub remark: bool,
    built_n: usize,
}

impl RoughState {
    pub fn new(
        kind: &str,
        partials: Option<usize>,
        level: Option<f32>,
        blend: Option<f32>,
    ) -> Self {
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
            blend: blend.filter(|b| b.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0),
            blend_slider: blend.filter(|b| b.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0),
            cut_applied: 0.15,
            saved: None,
            field: None,
            rough_field: None,
            harm_field: None,
            harmonicity: None,
            wells: Vec::new(),
            well_positions: Vec::new(),
            chords: Vec::new(),
            named: Vec::new(),
            curve: Vec::new(),
            selected: None,
            strip: Strip::default(),
            strip_for: None,
            scale_playback: None,
            notice: None,
            dirty: true,
            remix: true,
            restyle: true,
            remark: true,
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

    /// A chord to play with this mode's timbre, so what is heard is what the
    /// field was computed from.
    pub fn play(&self, pitches: Vec<f64>, seconds: f32) -> Play {
        let timbre = self.timbre();
        Play { pitches, seconds, partials: Some((timbre.ratios, timbre.amps)) }
    }

    /// Recompute the scale strip for the chords in `text`. Any unreadable
    /// chord empties the strip and is reported; empty text is not an error.
    pub fn restrip(&mut self, text: &str) {
        let timbre = self.timbre();
        let parsed = chord_math::theory::parse_progression_any(text);
        self.scale_playback = None;
        self.strip = if parsed.errors.is_empty() {
            let notes = roughness::stack(&parsed.chords);
            let rough = roughness::probe(&timbre, &notes, PROBE_STEPS);
            // Harmonicity scores the extra voice together with the whole
            // stack; it is skipped while the measure is roughness alone.
            let harmonic = if self.blend > 0.0 {
                // Reuse the model built for the field when there is one.
                match &self.harmonicity {
                    Some(model) => model.probe(&notes, PROBE_STEPS),
                    None => Harmonicity::new(&timbre).probe(&notes, PROBE_STEPS),
                }
            } else {
                Vec::new()
            };
            let curve = mix_curves(&rough, &harmonic, self.blend);
            let dips = roughness::dips(&curve);
            let stacks: Vec<Vec<f64>> = (1..=parsed.chords.len().min(MAX_STAGES))
                .map(|k| roughness::stack(&parsed.chords[..k]))
                .collect();
            let stages = scale::growing(
                &timbre,
                self.harmonicity.as_ref(),
                &stacks,
                self.blend,
                self.cut_applied as f64,
                PROBE_STEPS,
            );
            Strip {
                notes,
                curve,
                dips,
                errors: Vec::new(),
                stages,
                stages_cut: self.cut_applied,
                chords: parsed.chords.len(),
            }
        } else {
            Strip { errors: parsed.errors, ..Strip::default() }
        };
        self.strip_for = Some((text.to_string(), timbre, self.blend));
    }

    /// The dips that count as scale notes: at least `cut` times as deep as
    /// the deepest one.
    pub fn marked_dips(&self) -> Vec<Dip> {
        scale::marked(&self.strip.dips, self.cut as f64)
    }

    /// The named scales closest to the marked dips, best first.
    pub fn matches(&self) -> Vec<Match> {
        let cents: Vec<f64> = self.marked_dips().iter().map(|d| d.semis * 100.0).collect();
        if cents.is_empty() {
            return Vec::new();
        }
        scale::rank(&cents, false, &scale::builtin(), MATCH_CENTS, 3)
    }

    /// How many of the marked dips sit on notes already sounding, of how
    /// many, with the two ends of the octave as one note.
    pub fn marked_on_notes(&self) -> (usize, usize) {
        let marked = scale::one_octave(&self.marked_dips());
        (marked.iter().filter(|d| scale::on_a_note(d, &self.strip.notes)).count(), marked.len())
    }

    /// Write the marked dips as a Scala file in `scales/`, and say where.
    pub fn save_scale(&mut self) {
        let marked = self.marked_dips();
        // The settings the strip was made with, not ones changed since.
        let Some((text, timbre, blend)) = self.strip_for.clone() else { return };
        if marked.is_empty() {
            self.saved = Some("Nothing to save: no dips are marked.".into());
            return;
        }
        let source = text.trim().to_string();
        let file = scale::scl_text(&timbre, &source, &marked, blend, self.cut as f64);
        let stem = format!("{source}-blend{blend:.2}").replace('.', "p");
        self.saved = Some(match scale::save_new(std::path::Path::new("scales"), &stem, &file) {
            Ok(path) => format!("Saved {}", path.display()),
            Err(e) => format!("Could not save: {e}"),
        });
    }

    /// Start playing the marked dips in rising order.
    pub fn start_scale(&mut self, queue: &mut PlayQueue) {
        let pitches: Vec<f64> =
            self.marked_dips().iter().map(|d| roughness::HELD_MIDI + d.semis).collect();
        if let Some(first) = pitches.first() {
            queue.0.push(self.play(vec![*first], SCALE_STEP_SECONDS * 1.5));
            self.scale_playback = Some(ScalePlayback {
                pitches,
                index: 0,
                timer: Timer::from_seconds(SCALE_STEP_SECONDS, TimerMode::Repeating),
            });
        }
    }

    /// Wells on show, smoothest first: doublings left out when hidden, and
    /// no more than can be drawn.
    pub fn shown_wells(&self) -> Vec<usize> {
        (0..self.wells.len())
            .filter(|i| !(self.hide_doublings && self.wells[*i].doubling))
            .take(MAX_WELL_MARKERS)
            .collect()
    }

    /// MIDI pitches of a selection, held voice included.
    pub fn pitches_of(&self, picked: Picked) -> Vec<f64> {
        match picked {
            Picked::Well(i) => self.wells.get(i).map_or(Vec::new(), |w| {
                std::iter::once(roughness::HELD_MIDI)
                    .chain(w.semis.iter().map(|s| roughness::HELD_MIDI + s))
                    .collect()
            }),
            Picked::Chord(i) => self
                .chords
                .get(i)
                .map_or(Vec::new(), |c| c.pitches.iter().map(|p| *p as f64).collect()),
            Picked::Named(i) => self.named.get(i).map_or(Vec::new(), |c| {
                std::iter::once(roughness::HELD_MIDI)
                    .chain(c.semis.iter().map(|s| roughness::HELD_MIDI + s))
                    .collect()
            }),
        }
    }

    /// A value of the field on show as a share of its range, 0 to 1.
    pub fn share(&self, value: f64) -> f32 {
        self.field.as_ref().map_or(0.0, |f| f.normalised(value))
    }

    /// Roughness share (low is smooth) and harmonicity share (high is
    /// harmonic) of a chord given by its free voices, each taken over that
    /// measure's own range in the region.
    pub fn shares(&self, free_semis: &[f64]) -> (f32, f32) {
        let (Some(rough), Some(harmonic), Some(model)) =
            (&self.rough_field, &self.harm_field, &self.harmonicity)
        else {
            return (0.0, 0.0);
        };
        shares_of(&self.timbre(), rough, harmonic, model, free_semis)
    }

    /// The 12-note chord nearest a well, and the total movement in semitones
    /// to reach it.
    pub fn nearest_chord(&self, well: &Well) -> Option<(usize, f64)> {
        self.chords
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let moved: f64 = c.pitches[1..]
                    .iter()
                    .zip(&well.semis)
                    .map(|(p, s)| (*p as f64 - roughness::HELD_MIDI - s).abs())
                    .sum();
                (i, moved)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

fn shares_of(
    timbre: &Timbre,
    rough: &Field,
    harmonic: &Field,
    model: &Harmonicity,
    free_semis: &[f64],
) -> (f32, f32) {
    let all: Vec<f64> = std::iter::once(0.0).chain(free_semis.iter().copied()).collect();
    (
        rough.normalised(roughness::chord(timbre, &all)),
        harmonic.normalised(model.field_value(free_semis)),
    )
}

/// Everything this mode spawns, so leaving it can clear the scene.
#[derive(Component)]
pub struct RoughEntity;

/// The generated field mesh (3-voice surface or 4-voice cloud).
#[derive(Component)]
pub struct RoughCloud;

/// A well marker.
#[derive(Component)]
pub struct RoughWell;

/// A 12-note chord dot.
#[derive(Component)]
pub struct RoughChord;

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
        dots.push(ChordDot {
            pitches,
            rough_share: 0.0,
            harm_share: 0.0,
            position: position(n, &semis, field.normalised(value)),
        });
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
            rough.rough_field = None;
            rough.harm_field = None;
            rough.harmonicity = None;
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
    if !rough.dirty && !rough.remix {
        return;
    }
    let timbre = rough.timbre();
    if rough.dirty || rough.rough_field.is_none() {
        // Timbre or voice count changed: both measures are recomputed. A
        // change of blend alone only mixes them again.
        let model = Harmonicity::new(&timbre);
        rough.rough_field = Some(roughness::field(&timbre, n, grid_step(n)));
        rough.harm_field = Some(model.field(n, grid_step(n)));
        rough.harmonicity = Some(model);
    }
    rough.dirty = false;
    rough.remix = false;
    rough.restyle = true;
    rough.remark = true;
    rough.built_n = n;
    rough.selected = None;
    for entity in &existing {
        commands.entity(entity).despawn();
    }

    let (Some(rough_field), Some(harm_field), Some(model)) =
        (rough.rough_field.take(), rough.harm_field.take(), rough.harmonicity.take())
    else {
        // Cannot happen (the three are set and cleared together); if it
        // ever did, start over instead of leaving an empty scene.
        rough.dirty = true;
        return;
    };
    let blend = rough.blend;
    let (field, wells) =
        mixed_wells(&timbre, &rough_field, &harm_field, &model, blend, REFINED_WELLS);
    let shares = |semis: &[f64]| shares_of(&timbre, &rough_field, &harm_field, &model, semis);
    rough.chords = chord_dots(&field);
    for dot in &mut rough.chords {
        let semis: Vec<f64> =
            dot.pitches[1..].iter().map(|p| *p as f64 - roughness::HELD_MIDI).collect();
        (dot.rough_share, dot.harm_share) = shares(&semis);
    }
    rough.wells = wells;
    rough.well_positions = rough
        .wells
        .iter()
        // On the surface, sit the marker on top of it instead of half inside.
        .map(|w| position(n, &w.semis, field.normalised(w.value)) + Vec3::Y * if n == 3 { 0.1 } else { 0.0 })
        .collect();
    let lift = Vec3::Y * if n == 3 { 0.1 } else { 0.0 };
    rough.named = roughness::named_chords(n)
        .into_iter()
        .map(|(name, semis)| {
            let (rough_share, harm_share) = shares(&semis);
            let value = mixed_cost(rough_share, harm_share, blend) as f64;
            let to_well = rough
                .wells
                .iter()
                .map(|w| w.semis.iter().zip(&semis).map(|(a, b)| (a - b).abs()).sum::<f64>())
                .min_by(f64::total_cmp);
            let position = position(n, &semis, field.normalised(value)) + lift;
            NamedDot { name, semis, rough_share, harm_share, position, to_well }
        })
        .collect();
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
    for dot in &rough.chords {
        let kind = theory::classify(&dot.pitches).map(|c| c.type_index);
        let radius = match (kind, n) {
            (Some(_), _) => 0.17,
            (None, 2) => 0.10,
            (None, 3) => 0.07,
            (None, _) => 0.05,
        };
        commands.spawn((
            RoughEntity,
            RoughChord,
            Mesh3d(palette.mesh()),
            MeshMaterial3d(palette.material(kind)),
            Transform::from_translation(dot.position + lift).with_scale(Vec3::splat(radius)),
        ));
    }
    rough.field = Some(field);
    rough.rough_field = Some(rough_field);
    rough.harm_field = Some(harm_field);
    rough.harmonicity = Some(model);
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

/// Keep the scale strip in step with the chord box and the timbre.
pub fn sync_strip(view: Res<ViewState>, mut rough: ResMut<RoughState>) {
    let current = rough.timbre();
    let fresh = rough
        .strip_for
        .as_ref()
        .is_some_and(|(text, timbre, blend)| {
            *text == view.progression_text && *timbre == current && *blend == rough.blend
        })
        // The dip counts depend on the depth cut; it is taken up when let go.
        && (rough.strip.stages.is_empty() || rough.strip.stages_cut == rough.cut_applied);
    if !fresh {
        rough.restrip(&view.progression_text);
    }
}

/// Step through the scale while it is being played.
pub fn scale_playback(
    mut rough: ResMut<RoughState>,
    mut queue: ResMut<PlayQueue>,
    time: Res<Time>,
) {
    let Some(playback) = rough.scale_playback.as_mut() else { return };
    if !playback.timer.tick(time.delta()).just_finished() {
        return;
    }
    playback.index += 1;
    match playback.pitches.get(playback.index).copied() {
        Some(pitch) => {
            let play = rough.play(vec![pitch], SCALE_STEP_SECONDS * 1.5);
            queue.0.push(play);
        }
        None => rough.scale_playback = None,
    }
}

/// Respawn the well markers: solid dots, the smoothest largest.
pub fn mark_wells(
    mut rough: ResMut<RoughState>,
    palette: Res<Palette>,
    existing: Query<Entity, With<RoughWell>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    if !rough.remark {
        return;
    }
    rough.remark = false;
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let material =
        materials.add(StandardMaterial { base_color: WELL_COLOUR, unlit: true, ..default() });
    let shown = rough.shown_wells();
    for (rank, &index) in shown.iter().enumerate() {
        let t = rank as f32 / shown.len().max(2) as f32;
        commands.spawn((
            RoughEntity,
            RoughWell,
            Mesh3d(palette.mesh()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(rough.well_positions[index])
                .with_scale(Vec3::splat(0.24 - 0.14 * t)),
        ));
    }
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
    let mesh = cloud_mesh(field, rough.level, rough.hide_doublings);
    // At level 0 there is nothing to draw; do not hand Bevy an empty mesh.
    if mesh.count_vertices() == 0 {
        return;
    }
    commands.spawn((
        RoughEntity,
        RoughCloud,
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(field_material(&mut materials)),
    ));
}

/// Click (press and release without dragging) selects the nearest well or
/// 12-note chord under the cursor and plays it. Wells win ties.
pub fn pick(
    mut rough: ResMut<RoughState>,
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
    if start.distance(cursor) > 4.0 || hover.0 {
        return;
    }
    let (camera, camera_transform) = *camera;
    let reach = |world: Vec3| {
        camera
            .world_to_viewport(camera_transform, world)
            .ok()
            .map(|screen| screen.distance(cursor))
            .filter(|pixels| *pixels <= PICK_PIXELS)
    };
    let wells = rough
        .shown_wells()
        .into_iter()
        .filter_map(|i| reach(rough.well_positions[i]).map(|d| (Picked::Well(i), d)));
    let chords = rough
        .chords
        .iter()
        .enumerate()
        .filter_map(|(i, c)| reach(c.position).map(|d| (Picked::Chord(i), d + 1.0)));
    let named = rough
        .named
        .iter()
        .enumerate()
        .filter_map(|(i, c)| reach(c.position).map(|d| (Picked::Named(i), d + 0.5)));
    let best = wells.chain(named).chain(chords).min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((picked, _)) = best {
        rough.selected = Some(picked);
        let play = rough.play(rough.pitches_of(picked), PICK_SECONDS);
        queue.0.push(play);
    }
}

/// Outline of the region, the selection and, for 2 voices, the curve itself.
pub fn draw(rough: Res<RoughState>, mut gizmos: Gizmos) {
    let Some(field) = rough.field.as_ref() else { return };
    let n = field.n;
    let selected = match rough.selected {
        Some(Picked::Well(i)) => rough.well_positions.get(i).copied(),
        Some(Picked::Chord(i)) => rough.chords.get(i).map(|c| c.position),
        Some(Picked::Named(i)) => rough.named.get(i).map(|c| c.position),
        None => None,
    };
    for dot in &rough.named {
        gizmos.sphere(dot.position, 0.3, NAMED_COLOUR);
    }
    if let Some(at) = selected {
        gizmos.sphere(at, 0.5, Color::WHITE);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_follows_the_chord_text() {
        let mut rough = RoughState::new("harmonic", None, None, None);
        rough.restrip("C");
        assert_eq!(rough.strip.notes, vec![0.0, 4.0, 7.0]);
        assert!(rough.strip.errors.is_empty());
        assert_eq!(rough.strip.curve.len(), PROBE_STEPS + 1);
        for target in [4.0, 7.0] {
            assert!(
                rough.strip.dips.iter().any(|d| (d.semis - target).abs() < 0.05),
                "no dip at {target}"
            );
        }
        let marked = rough.marked_dips();
        assert!(!marked.is_empty() && marked.len() <= rough.strip.dips.len());
        rough.cut = 0.0;
        assert_eq!(rough.marked_dips().len(), rough.strip.dips.iter().filter(|d| d.depth > 0.0).count());

        rough.restrip("C Xq");
        assert!(rough.strip.curve.is_empty() && rough.strip.dips.is_empty());
        assert_eq!(rough.strip.errors.len(), 1);
        assert!(rough.marked_dips().is_empty());

        rough.restrip("");
        assert!(rough.strip.curve.is_empty() && rough.strip.errors.is_empty());
    }

    #[test]
    fn strip_follows_the_blend() {
        let mut rough = RoughState::new("harmonic", None, None, None);
        rough.restrip("C");
        let plain: Vec<f64> = rough.strip.dips.iter().map(|d| d.semis).collect();
        assert!(rough.strip.curve.iter().all(|p| (0.0..=1.0).contains(&p.1)));

        rough.blend = 1.0;
        rough.restrip("C");
        assert_eq!(rough.strip.curve.len(), PROBE_STEPS + 1);
        assert!(rough.strip.errors.is_empty());
        assert!(rough.strip.curve.iter().all(|p| p.1.is_finite() && (0.0..=1.0).contains(&p.1)));
        // Harmonicity alone gives a different curve from roughness alone.
        let harmonic: Vec<f64> = rough.strip.dips.iter().map(|d| d.semis).collect();
        assert_ne!(plain, harmonic);
        // The fifth above C fits the chord's one fundamental: a dip either way.
        assert!(rough.strip.dips.iter().any(|d| (d.semis - 7.0).abs() < 0.1));

        rough.blend = 0.5;
        rough.restrip("Xq");
        assert!(rough.strip.curve.is_empty() && rough.strip.errors.len() == 1);
        rough.restrip("");
        assert!(rough.strip.curve.is_empty() && rough.strip.errors.is_empty());
    }

    #[test]
    fn curves_mix_like_fields() {
        let rough = [(0.0, 2.0), (1.0, 4.0), (2.0, 3.0)];
        let harmonic = [(0.0, 10.0), (1.0, 30.0), (2.0, 20.0)];
        let ends = |blend| mix_curves(&rough, &harmonic, blend).iter().map(|p| p.1).collect::<Vec<_>>();
        assert_eq!(ends(0.0), vec![0.0, 1.0, 0.5]);
        assert_eq!(ends(1.0), vec![1.0, 0.0, 0.5]);
        assert_eq!(mix_curves(&rough, &[], 0.7).iter().map(|p| p.1).collect::<Vec<_>>(), vec![0.0, 1.0, 0.5]);
        // A flat curve has no range: it mixes to zero, not NaN.
        let flat = [(0.0, 5.0), (1.0, 5.0)];
        assert!(mix_curves(&flat, &flat, 0.5).iter().all(|p| p.1.is_finite()));
    }

    #[test]
    fn chords_keep_their_own_size_in_the_strip() {
        let mut rough = RoughState::new("harmonic", None, None, None);
        rough.restrip("C Cmaj7");
        assert_eq!(rough.strip.notes, vec![0.0, 4.0, 7.0, 11.0]);
    }

    #[test]
    fn positions_are_one_unit_per_semitone() {
        for n in [2, 3, 4] {
            let a = position(n, &[1.0, 5.0, 9.0], 0.5);
            let b = position(n, &[3.0, 5.0, 9.0], 0.5);
            assert!((a.distance(b) - 2.0).abs() < 1e-5);
        }
    }
}
