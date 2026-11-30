//! The progression: parsing it into a path, playing it, and drawing the path,
//! the shape outline and the selection marker as gizmo lines.

use bevy::prelude::*;
use chord_math::{space, theory};

use crate::audio::{Play, PlayQueue};
use crate::state::{Points, ViewState, to_vec3};

const STEP_SECONDS: f32 = 1.0;
const PATH_COLOUR: Color = Color::srgb(1.0, 0.98, 0.92);
const GUIDE_COLOUR: Color = Color::srgba(0.55, 0.60, 0.66, 0.55);
const GLUE_COLOUR: Color = Color::srgb(0.95, 0.55, 0.20);

#[derive(Resource, Default)]
pub struct ProgressionState {
    /// The last progression that parsed cleanly, placed in voice space.
    pub placed: space::Placed,
    /// Problems with the text currently in the box.
    pub errors: Vec<String>,
    /// Why the path was cleared, if it was.
    pub message: Option<String>,
    /// Voice count the path was placed for.
    pub n: usize,
    pub playing: Option<Playback>,
}

pub struct Playback {
    pub index: usize,
    pub timer: Timer,
}

impl ProgressionState {
    /// Re-read the progression text. Bad text keeps the previous path, unless
    /// the voice count changed, in which case the old path no longer fits and
    /// is cleared.
    pub fn apply(&mut self, text: &str, n: usize) {
        let parsed = theory::parse_progression(text, n);
        let voices_changed = self.n != n;
        self.errors = parsed.errors;
        self.message = None;
        if self.errors.is_empty() {
            let chords: Vec<Vec<f64>> = parsed
                .chords
                .iter()
                .map(|c| c.iter().map(|&p| p as f64).collect())
                .collect();
            self.placed = space::place_progression(&chords);
            self.n = n;
            self.playing = None;
        } else if voices_changed {
            self.placed = space::Placed::default();
            self.n = n;
            self.playing = None;
            // Say "doesn't fit" only when that is the whole problem.
            let only_fit = self.errors.iter().all(|e| e.contains(" needs "));
            self.message = Some(if only_fit {
                format!("Path cleared: it doesn't fit {n} voices.")
            } else {
                "Path cleared: the text has errors.".to_string()
            });
        }
    }

    pub fn current(&self) -> Option<usize> {
        self.playing.as_ref().map(|p| p.index)
    }

    pub fn start(&mut self, queue: &mut PlayQueue) {
        if let Some(first) = self.placed.voicings.first() {
            queue.0.push(Play::plain(first.clone(), STEP_SECONDS * 1.3));
            self.playing = Some(Playback {
                index: 0,
                timer: Timer::from_seconds(STEP_SECONDS, TimerMode::Repeating),
            });
        }
    }
}

/// Keep the path in step with the voice count.
pub fn sync_progression(view: Res<ViewState>, mut progression: ResMut<ProgressionState>) {
    if progression.n != view.n {
        progression.apply(&view.progression_text, view.n);
        // An empty box at a new voice count is not an error.
        progression.n = view.n;
    }
}

pub fn advance_playback(
    mut progression: ResMut<ProgressionState>,
    mut queue: ResMut<PlayQueue>,
    time: Res<Time>,
) {
    let count = progression.placed.voicings.len();
    let Some(playback) = progression.playing.as_mut() else { return };
    if !playback.timer.tick(time.delta()).just_finished() {
        return;
    }
    let next = playback.index + 1;
    if next >= count {
        progression.playing = None;
        return;
    }
    playback.index = next;
    queue.0.push(Play::plain(progression.placed.voicings[next].clone(), STEP_SECONDS * 1.3));
}

pub fn draw(
    view: Res<ViewState>,
    points: Res<Points>,
    progression: Res<ProgressionState>,
    mut gizmos: Gizmos,
) {
    let n = view.n;
    let project = |coords: &[f64]| to_vec3(space::project(coords, &view.angles));

    // Outline of the folded shape.
    if view.fold_t >= 0.999 {
        let guide = space::folded_guide(n);
        let ends = n * (n - 1); // the two end simplices come first
        for (i, (a, b)) in guide.iter().enumerate() {
            // For 2 voices the two ends are the same edge, flipped: mark them.
            let colour = if n == 2 && i < ends { GLUE_COLOUR } else { GUIDE_COLOUR };
            gizmos.line(project(a), project(b), colour);
        }
    }

    // Selected chord.
    if let Some(data) = view.selected.and_then(|i| points.data.get(i)) {
        gizmos.sphere(data.position(view.eased_fold()), 0.34, Color::WHITE);
    }

    // Progression path: only once the view has settled, since the raw and
    // folded paths are different curves.
    if !view.settled() || progression.n != n {
        return;
    }
    let placed = &progression.placed;
    let folded_origin = space::folded_origin(n);
    let raw_origin = space::raw_origin(n);
    let node = |voicing: &[f64]| {
        if view.folded {
            project(&space::coords(&space::fold(voicing), &folded_origin))
        } else {
            project(&space::coords(voicing, &raw_origin))
        }
    };
    for (i, voicing) in placed.voicings.iter().enumerate() {
        let active = progression.current() == Some(i);
        let radius = if active { 0.5 } else { 0.28 };
        gizmos.sphere(node(voicing), radius, PATH_COLOUR);
    }
    for (from, moves) in placed.voicings.iter().zip(&placed.moves) {
        if view.folded {
            for line in space::sample_path(from, moves, 24) {
                gizmos.linestrip(line.iter().map(|c| project(c)), PATH_COLOUR);
            }
        } else {
            let to: Vec<f64> = from.iter().zip(moves).map(|(p, m)| p + m).collect();
            gizmos.line(node(from), node(&to), PATH_COLOUR);
        }
    }
}
