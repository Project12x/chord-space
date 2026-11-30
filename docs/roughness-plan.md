# Roughness Landscape Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a Roughness mode to the Chord Space viewer: the roughness field over voice space for 2 to 4 voices, its wells, and a scale strip read off stacked chords.

**Architecture:** All maths goes in a new dependency-free module `chord-math/src/roughness.rs`. The app gets one new module `rough.rs` with its own state and entities; the existing Chords systems are gated on the mode and otherwise untouched. The field is computed on the CPU from one two-voice table.

**Tech Stack:** Rust 1.99.1, Bevy 0.20.1, bevy_egui 0.43.1, bevy_panorbit_camera 0.36.0 (all already in the workspace; no new dependencies).

**Spec:** `docs/roughness-design.md`

## Global Constraints

- Pair formula and constants exactly as in the spec: `s = 0.24 / (0.0207 * f1 + 18.96)`, `d = min(a1, a2) * (5 * exp(-3.51 * s * df) - 5 * exp(-5.75 * s * df))`, each pair of partials once. Implemented afresh; no code copied from the source page.
- Held voice: MIDI 60, `261.625_565_3` Hz. Free voices: 0 to 12 semitones above it, in rising order (the wedge).
- Roughness mode: 2, 3 and 4 voices only.
- Default timbre: 7 harmonic partials, each 0.88 times the one below.
- Wells and dips are never snapped to piano notes or ratios; ratio names are labels shown with their offset.
- The panel never calls roughness "consonance" or ranks chords as better or worse.
- Colour: dark blue (smooth) to yellow (rough). No purple-led palette.
- Maths is durable (tested); the picture is volatile look work: build, existing tests, one screenshot per voice count, owner looks. No snapshot tests of the picture.
- Every behaviour commit updates `CHANGELOG.md` in the same commit. Work on `main`; no push.
- Chords mode must look and behave as it does today (one `--screenshot` of the default view before and after, compared by eye).

## Review Focus

- A timbre with one partial (pure sines): few or no wells. Expect an empty ladder and a plain message, not a crash or a division by zero in colour scaling.
- Switching to Roughness while Voices is 5 or 6: expect the voice count to drop to 4 and say so, and return to Chords to keep working.
- Level slider at its ends: no dots drawn, or every dot drawn. Expect both to render and the wells to stay visible.
- Stretched or odd timbres: wells no longer sit near 2:1 or 3:2. Expect the label to show the real offset, not a ratio name that looks exact.
- Dragging a timbre slider: the field must not be rebuilt every frame while it is unchanged; expect a rebuild only when a value changed.
- Chord box empty or unreadable in Roughness mode: expect an empty strip with the existing error text, and the previous strip not left on screen.

---

### Task 1: Roughness maths

**Files:**
- Create: `crates/chord-math/src/roughness.rs`
- Modify: `crates/chord-math/src/lib.rs` (add `pub mod roughness;`), `crates/chord-math/src/theory.rs`, `CHANGELOG.md`

**Interfaces (produces):**

```rust
pub const HELD_MIDI: f64 = 60.0;
pub fn hz(semis_above_held: f64) -> f64;
pub struct Timbre { pub ratios: Vec<f64>, pub amps: Vec<f64> }
impl Timbre {
    pub fn harmonic(partials: usize, rolloff: f64) -> Self;          // ratios 1,2,3..
    pub fn odd(partials: usize, rolloff: f64) -> Self;               // ratios 1,3,5..
    pub fn stretched(partials: usize, rolloff: f64, octave: f64) -> Self; // ratio k -> octave^log2(k)
}
pub fn pair(f1: f64, a1: f64, f2: f64, a2: f64) -> f64;             // order-free
pub fn between(t: &Timbre, hz_a: f64, hz_b: f64) -> f64;            // two voices, cross partials only
pub fn within(t: &Timbre, hz: f64) -> f64;                          // one voice's own partials
pub fn chord(t: &Timbre, semis: &[f64]) -> f64;                     // every pair of partials, all voices
pub struct Sample { pub at: [u16; 3], pub value: f32 }              // grid indices of the free voices
pub struct Field { pub n: usize, pub step: f64, pub size: usize, pub samples: Vec<Sample>, pub min: f32, pub max: f32 }
pub fn field(t: &Timbre, n: usize, step: f64) -> Field;             // n in 2..=4, wedge only, held voice included
pub struct Well { pub semis: Vec<f64>, pub value: f64, pub doubling: bool }
pub fn wells(t: &Timbre, field: &Field) -> Vec<Well>;               // smoothest first
pub fn nearest_ratio(semis: f64) -> (u32, u32, f64);                // (p, q, offset in semitones)
pub struct Dip { pub semis: f64, pub value: f64, pub depth: f64 }
pub fn probe(t: &Timbre, notes: &[f64], steps: usize) -> Vec<(f64, f64)>; // probe 0..=12 vs notes
pub fn dips(curve: &[(f64, f64)]) -> Vec<Dip>;
pub fn stack(chords: &[Vec<i32>]) -> Vec<f64>;                      // MIDI -> semis above held, each pitch once
// theory.rs
pub fn parse_chord_any(token: &str) -> Result<Vec<i32>, String>;    // smallest voice count 2..=6 that parses
```

Approach notes: `field` builds one two-voice table over the grid with `between` and sums lookups, adding `within` for each voice. `wells` takes grid samples no higher than any neighbour inside the wedge, then refines each on `chord` by coordinate descent within one grid step; `doubling` is true when any two voices (held included) are within 0.05 semitone of 0 or 12 apart. A dip's `depth` is its drop below the lower of the two peaks beside it (curve ends count as peaks). `nearest_ratio` uses the fixed list 1:1 16:15 10:9 9:8 8:7 7:6 6:5 5:4 9:7 4:3 7:5 10:7 3:2 8:5 5:3 7:4 16:9 9:5 15:8 2:1.

- [ ] **Step 1: Write the failing tests** (in `roughness.rs`, `#[cfg(test)]`), default timbre `Timbre::harmonic(7, 0.88)`:
  - `pair_matches_hand_value`: `pair(440.0, 1.0, 466.0, 1.0)` equals the formula evaluated in the test from the constants to 1e-12; `pair(a,b)` equals `pair(b,a)`; `pair(440.0, 1.0, 440.0, 1.0) == 0.0`.
  - `chord_is_sum_of_pairs`: for `[0.0, 3.86, 7.02, 9.69]`, `chord` equals the sum of `between` over the 6 voice pairs plus `within` for the 4 voices, to 1e-9; unchanged when the slice is reversed.
  - `two_voice_wells_sit_on_simple_ratios`: `wells(field(t, 2, 0.05))` contains a well within 0.02 semitone of each of 3:2, 4:3, 5:4, 6:5 and 5:3 (in semitones: `12*log2(p/q)`), and the first non-doubling well is the 3:2 one.
  - `just_major_triad_is_a_well`: for n = 3, some well lies within 0.03 semitone of `(3.863, 7.020)`.
  - `field_matches_chord`: every 97th sample of `field(t, 4, 0.5)` equals `chord` at that point to 1e-4 relative, and all samples satisfy `at[0] <= at[1] <= at[2]`; `field(t, 4, 0.5).samples.len() == 2925` (25·26·27/6).
  - `probe_of_one_note_has_the_two_voice_wells`: `dips(probe(t, &[0.0], 2400))` has dips within 0.02 of 3:2, 4:3 and 5:4, each with `depth > 0`.
  - `pure_sine_has_no_crash`: `wells(&Timbre::harmonic(1, 0.88), &field(.., 3, 0.25))` returns without panic and `field.max >= field.min`.
  - `stack_keeps_each_pitch_once`: `stack(&[vec![60,64,67], vec![60,65,69]]) == [0.0, 4.0, 5.0, 7.0, 9.0]`.
  - `nearest_ratio_reports_offset`: `nearest_ratio(7.0)` is `(3, 2, off)` with `off` within 1e-3 of `-0.01955`.
  - In `theory.rs`: `parse_chord_any("C") == [60, 64, 67]`, `parse_chord_any("Cmaj7")` has 4 notes, `parse_chord_any("Xq")` is an error.
- [ ] **Step 2:** Run `cargo test -p chord-math roughness` and `cargo test -p chord-math parse_chord_any`. Expected: fails to compile (items not defined).
- [ ] **Step 3:** Implement the interfaces above.
- [ ] **Step 4:** Run `cargo test -p chord-math`. Expected: all pass (25 existing plus the new ones).
- [ ] **Step 5: Mutation check.** Swap the two exponent constants (3.51 and 5.75) in `pair`; run the tests; expected: `pair_matches_hand_value` and `two_voice_wells_sit_on_simple_ratios` fail. Restore; rerun; expected: pass. Record the result in the CHANGELOG entry.
- [ ] **Step 6:** Commit `feat: roughness field, wells and probe curve in chord-math` with the CHANGELOG entry.

### Task 2: Mode switch and the field on screen

**Files:**
- Create: `crates/chord-space/src/rough.rs`
- Modify: `crates/chord-space/src/main.rs`, `state.rs`, `ui.rs`, `CHANGELOG.md`

**Interfaces:**
- Consumes: `roughness::{Timbre, Field, field}`, existing `ViewState`, `Options`, `UiHover`, `PlayQueue`.
- Produces:
  - `state.rs`: `pub enum Mode { Chords, Roughness }`; `ViewState.mode: Mode`; `Options.mode`, `Options.timbre: String`, `Options.level: Option<f32>`; flags `--mode roughness`, `--timbre harmonic|odd|stretched`, `--level <0..1>`.
  - `rough.rs`: `pub enum TimbreKind { Harmonic, Odd, Stretched }`; `#[derive(Resource)] pub struct RoughState { pub kind: TimbreKind, pub partials: usize, pub rolloff: f64, pub octave: f64, pub level: f32, pub hide_doublings: bool, pub cut: f32, pub field: Option<Field>, pub wells: Vec<Well>, pub selected: Option<usize>, pub dirty: bool, pub restyle: bool }` with `pub fn timbre(&self) -> Timbre`; `pub fn position(n: usize, semis: &[f64], value_norm: f32) -> Vec3` (the one place that maps a point of the region to the scene; wells, chord dots and picking all use it); marker components `RoughCloud`, `RoughChord(Vec<i32>)`; systems `rebuild`, `apply_level`, `draw`.

What is drawn (grid steps are the builder's to tune; start values given):
- 2 voices: the curve as a gizmo linestrip, x = interval, y = normalised roughness × 6. Step 0.01.
- 3 voices: one triangle mesh over the wedge, x and z = the two intervals, y = normalised roughness × 5, vertex colours by value, unlit. Step 0.05.
- 4 voices: one generated mesh of small octahedra, one per sample with normalised value ≤ `level`, vertex colours by value, unlit; regenerated only when `level` or the field changes. Step 0.125. Default level 0.35.
- 12-note chords of the region (lowest note 60, the rest rising up to 72): small spheres at their place in the region (on the surface or curve for 3 and 2 voices), coloured by chord type with the existing `Palette`.
- A grey outline of the wedge.

Mode plumbing: every existing Update system except `frame_camera`, `audio::play_queued` and `scripted_screenshot` runs only in Chords mode; the `rough` systems run only in Roughness mode. Switching mode despawns the other mode's entities and sets the rebuild flag of the one entered. Entering Roughness with more than 4 voices sets Voices to 4. `frame_camera` uses radius 30 and focus zero in Roughness mode.

Panel in Roughness mode: Mode row (both modes), Voices 2 to 4, Timbre, Partials 1..=12, Roll-off 0.5..=1.0, Stretched octave 1.9..=2.2 (stretched only), Level (4 voices only), and a small note: "Roughness: beating between overtones (Sethares' formula). Not a ranking of chords. One voice is held at middle C." The Chords-only rows (View, Colour by, slice, rotation, flattened note) are hidden. `dirty` is set only when a control's value changed.

- [ ] **Step 1:** Save a baseline: `./target/debug/chord-space.exe --screenshot <scratch>/before.png` (default view).
- [ ] **Step 2:** Implement the above.
- [ ] **Step 3:** `cargo build -p chord-space`. Expected: builds with no new warnings. `cargo test -p chord-math`. Expected: pass.
- [ ] **Step 4:** Screenshots, each looked at: `--mode roughness --voices 2`, `--voices 3`, `--voices 4`, `--voices 4 --level 0.2`, `--voices 4 --level 1.0`, `--voices 3 --timbre stretched`, `--mode roughness --voices 6` (expect 4 voices shown), and the default Chords view again (expect the same picture as `before.png`). Expected: the curve's dips sit at the positions Task 1's test pins; the 3-voice surface shows the trench grid of the spike; the 4-voice cloud grows from pockets as the level rises.
- [ ] **Step 5:** Commit `feat: roughness mode showing the field for 2 to 4 voices`.

### Task 3: Wells, picking and timbre-true sound

**Files:**
- Modify: `crates/chord-space/src/rough.rs`, `audio.rs`, `ui.rs`, `path.rs` and `points.rs` (queue call sites only), `CHANGELOG.md`

**Interfaces:**
- Consumes: `roughness::{wells, nearest_ratio, Well}`, `rough::position`.
- Produces: `audio.rs`: `pub struct Play { pub pitches: Vec<f64>, pub seconds: f32, pub partials: Option<(Vec<f64>, Vec<f64>)> }`; `PlayQueue(pub Vec<Play>)`; `Play::plain(pitches, seconds)`. `chord_wav(pitches, seconds, ratios, amps)`; with `partials: None` it uses ratios `[1, 2, 3]` and amplitudes `[1.0, 0.30, 0.10]`, which is today's sound. Each partial outside 20 Hz to 6 kHz is skipped. `rough.rs`: system `pick`.

Behaviour:
- Wells drawn as gizmo spheres at `position(..)`, radius from 0.12 (roughest listed) to 0.45 (smoothest); doubling wells hidden while `hide_doublings` is on (default on). Selected well gets a white ring.
- Click (same press-release rule and 14 px reach as Chords mode) picks the nearest well or 12-note chord dot, wells winning ties, and plays it: pitches `60 + semis` with the held 60, using the current timbre.
- Panel: for a selected well, its intervals to 2 decimals, each with `p:q` and signed offset in cents, its roughness as a fraction of the field's range, and the distance in semitones to the nearest 12-note chord of the region; for a selected chord dot, its name and roughness. A ladder: the 12 smoothest shown wells, one row each, click to select and play. With no wells: "No wells for this timbre."

- [ ] **Step 1:** Add a test in `audio.rs`: `chord_wav(&[69.0], 0.5, &[1.0, 2.0, 3.0], &[1.0, 0.3, 0.1])` is 44 + 2·22050 bytes and starts with `RIFF`; with ratios `[1.0, 40.0]` the output equals the one for ratios `[1.0]` (the 17.6 kHz partial is skipped). Run `cargo test -p chord-space`. Expected: fails to compile.
- [ ] **Step 2:** Implement. Run `cargo test -p chord-space` and `cargo test -p chord-math`. Expected: pass.
- [ ] **Step 3:** Screenshots looked at: `--mode roughness --voices 3`, `--voices 4`, `--voices 3 --timbre odd`, `--voices 3` with one partial (add `--partials <n>` to `Options`). Expected: a marker in the pocket beside the C major dot for 3 voices; wells move with the timbre; one partial shows the "No wells" message or only broad wells, and does not crash.
- [ ] **Step 4:** Commit `feat: roughness wells with picking, ladder and timbre-true sound`.

### Task 4: Scale strip

**Files:**
- Modify: `crates/chord-space/src/rough.rs`, `ui.rs`, `CHANGELOG.md`

**Interfaces:**
- Consumes: `theory::parse_chord_any`, `roughness::{stack, probe, dips, nearest_ratio}`, `ViewState.progression_text`, `Play`.
- Produces: `RoughState.strip: Strip { notes: Vec<f64>, curve: Vec<(f64, f64)>, dips: Vec<Dip>, errors: Vec<String> }`; `RoughState::restrip(&mut self, text: &str)`; system `scale_playback`.

Behaviour: in Roughness mode an egui bottom panel shows the strip, drawn with the egui painter: the probe curve over one octave (2400 steps), a tick and note name at each piano note, a marker on every dip whose depth is at least `cut` × the deepest dip (slider 0..=1, default 0.15), each labelled with the nearest note name and its offset in cents. The text box is the existing progression box; tokens are split on whitespace (bracketed lists kept whole, as the existing parser does) and read with `parse_chord_any`. Any unreadable token empties the strip and shows the errors. The stacked notes are marked on the strip. Clicking a dip plays that pitch; "Play chords" plays the stacked notes together; "Play scale" plays the marked dips in rising order, 0.4 s apart. A line under the strip: "Scale: N notes" and "Dips are where one more voice beats least against these chords."

- [ ] **Step 1:** Add a test in `rough.rs`: after `restrip("C")` with the default timbre, `strip.notes == [0.0, 4.0, 7.0]`, the dips include one within 0.05 of 7.0 and one within 0.05 of 4.0 or 3.86, and `strip.errors` is empty; after `restrip("Xq")`, `curve` and `dips` are empty and `errors` has one entry; after `restrip("")`, everything is empty with no error. Run `cargo test -p chord-space`. Expected: fails to compile.
- [ ] **Step 2:** Implement. Run both test suites. Expected: pass.
- [ ] **Step 3:** Screenshots looked at: `--mode roughness --voices 4 --progression "C F G"`, `--progression "Dm7 G7 Cmaj7"`, `--progression "Xq"`, `--progression ""`. Expected: a readable strip with marked dips; error text and an empty strip for `Xq`.
- [ ] **Step 4:** Commit `feat: scale strip read off stacked chords`.

### Task 5: Docs and evidence

**Files:**
- Modify: `README.md`, `CHANGELOG.md`, `docs/roughness-design.md` (status line, and any call that changed while building)
- Create: `media/rough-n2.png`, `media/rough-n3.png`, `media/rough-n4.png`, `media/rough-strip.png`

- [ ] **Step 1:** README: a Roughness section (what it shows, the measure and its source, the new flags, what it does not claim), and the stage 2 shader volume under "not in this version". Keep the "gallery intake is pending" note and list the new pictures under it.
- [ ] **Step 2:** Save the four pictures with `--screenshot`; look at each.
- [ ] **Step 3:** `cargo test -p chord-math` and `cargo test -p chord-space`. Expected: pass.
- [ ] **Step 4:** Commit `docs: roughness mode in README with screenshots`.
