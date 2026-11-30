//! Shared state: what the viewer is showing and the points derived from it.

use bevy::prelude::*;
use chord_math::{space, theory};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColourBy {
    Type,
    Transposition,
}

/// Which picture is on screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Chords as points, raw or folded.
    Chords,
    /// The roughness landscape, see `rough`.
    Roughness,
}

/// Everything the panel controls. Systems react to the `needs_*` flags and
/// clear them; setters keep the flags honest.
#[derive(Resource)]
pub struct ViewState {
    pub mode: Mode,
    pub n: usize,
    /// Target view: false = raw voice space, true = folded.
    pub folded: bool,
    /// Animated blend, 0 = raw, 1 = folded.
    pub fold_t: f32,
    /// Rotation angles for hidden directions, see `space::rotate`.
    pub angles: Vec<f64>,
    pub tumble: bool,
    /// Show only chords whose pitches sum to this (mod 12).
    pub slice: Option<u8>,
    pub colour_by: ColourBy,
    pub selected: Option<usize>,
    pub progression_text: String,
    pub needs_rebuild: bool,
    pub needs_reproject: bool,
    pub needs_restyle: bool,
    pub needs_reframe: bool,
}

impl ViewState {
    pub fn new(n: usize, folded: bool, progression_text: String) -> Self {
        let n = n.clamp(2, 6);
        Self {
            mode: Mode::Chords,
            n,
            folded,
            fold_t: if folded { 1.0 } else { 0.0 },
            angles: vec![0.0; space::angle_count(n)],
            tumble: false,
            slice: None,
            colour_by: ColourBy::Type,
            selected: None,
            progression_text,
            needs_rebuild: true,
            needs_reproject: true,
            needs_restyle: true,
            needs_reframe: true,
        }
    }

    pub fn set_voices(&mut self, n: usize) {
        let n = n.clamp(2, 6);
        if n == self.n {
            return;
        }
        self.n = n;
        self.angles = vec![0.0; space::angle_count(n)];
        self.selected = None;
        self.slice = None;
        self.needs_rebuild = true;
        self.needs_reframe = true;
    }

    /// Eased blend used for every drawn position, so points, markers and
    /// picking always agree.
    pub fn eased_fold(&self) -> f32 {
        self.fold_t * self.fold_t * (3.0 - 2.0 * self.fold_t)
    }

    /// True once the fold animation has settled on one view.
    pub fn settled(&self) -> bool {
        self.fold_t <= 0.001 || self.fold_t >= 0.999
    }
}

pub struct PointData {
    pub pitches: Vec<i32>,
    pub raw_coords: Vec<f64>,
    pub folded_coords: Vec<f64>,
    pub raw: Vec3,
    pub folded: Vec3,
    pub type_index: Option<usize>,
    /// Sum of the pitches mod 12: which transposition slice the chord is in.
    pub sum_class: u8,
}

impl PointData {
    pub fn new(pitches: Vec<i32>) -> Self {
        let n = pitches.len();
        let as_f64: Vec<f64> = pitches.iter().map(|&p| p as f64).collect();
        Self {
            raw_coords: space::coords(&as_f64, &space::raw_origin(n)),
            folded_coords: space::coords(&space::fold(&as_f64), &space::folded_origin(n)),
            raw: Vec3::ZERO,
            folded: Vec3::ZERO,
            type_index: theory::classify(&pitches).map(|c| c.type_index),
            sum_class: pitches.iter().sum::<i32>().rem_euclid(12) as u8,
            pitches,
        }
    }

    pub fn position(&self, fold_t: f32) -> Vec3 {
        self.raw.lerp(self.folded, fold_t)
    }
}

#[derive(Resource, Default)]
pub struct Points {
    pub data: Vec<PointData>,
}

/// Marks a point entity; the index is into `Points::data`.
#[derive(Component)]
pub struct ChordPoint(pub usize);

/// True while the cursor is over the panel, so clicks there don't pick.
#[derive(Resource, Default)]
pub struct UiHover(pub bool);

pub fn to_vec3(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}

/// Pitches to play for a point: the voicing itself in raw view, close
/// position above middle C in folded view.
pub fn sounding_pitches(pitches: &[i32], folded: bool) -> Vec<f64> {
    let as_f64: Vec<f64> = pitches.iter().map(|&p| p as f64).collect();
    if folded {
        space::fold(&as_f64).iter().map(|p| p + 60.0).collect()
    } else {
        as_f64
    }
}

/// Command-line options, used to script screenshots for checking.
#[derive(Resource, Clone, Debug)]
pub struct Options {
    pub voices: usize,
    pub folded: bool,
    pub progression: String,
    pub screenshot: Option<String>,
    pub angles: Vec<f64>,
    pub slice: Option<u8>,
    pub colour_by: ColourBy,
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
    pub mode: Mode,
    /// Roughness mode: "harmonic", "odd" or "stretched".
    pub timbre: String,
    pub partials: Option<usize>,
    pub level: Option<f32>,
    /// Roughness mode: 0 roughness, 1 harmonicity, between a mix.
    pub blend: Option<f32>,
}

impl Options {
    pub fn from_args() -> Self {
        let mut options = Self {
            voices: 3,
            folded: true,
            progression: "Dm G C".to_string(),
            screenshot: None,
            angles: Vec::new(),
            slice: None,
            colour_by: ColourBy::Type,
            yaw: None,
            pitch: None,
            mode: Mode::Chords,
            timbre: "harmonic".to_string(),
            partials: None,
            level: None,
            blend: None,
        };
        let mut args = std::env::args().skip(1);
        while let Some(flag) = args.next() {
            let mut value = || args.next().unwrap_or_default();
            match flag.as_str() {
                "--voices" => options.voices = value().parse().unwrap_or(3),
                "--view" => options.folded = value() != "raw",
                "--progression" => options.progression = value(),
                "--screenshot" => options.screenshot = Some(value()),
                "--angles" => {
                    options.angles = value().split(',').filter_map(|a| a.parse().ok()).collect();
                }
                "--slice" => options.slice = value().parse().ok().filter(|s| *s < 12),
                "--colour" => {
                    if value() == "transposition" {
                        options.colour_by = ColourBy::Transposition;
                    }
                }
                "--yaw" => options.yaw = value().parse().ok(),
                "--pitch" => options.pitch = value().parse().ok(),
                "--mode" => {
                    if value() == "roughness" {
                        options.mode = Mode::Roughness;
                    }
                }
                "--timbre" => options.timbre = value(),
                "--partials" => options.partials = value().parse().ok(),
                "--level" => options.level = value().parse().ok(),
                "--blend" => options.blend = value().parse().ok(),
                other => eprintln!("ignoring unknown option {other}"),
            }
        }
        options
    }
}
