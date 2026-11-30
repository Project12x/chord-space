# Harmonicity and Blend Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Add harmonicity as a second measure in Roughness mode and a slider that blends it with roughness.

**Architecture:** New dependency-free module `chord-math/src/harmonicity.rs`. `roughness::Field` becomes a plain grid of values that any measure can fill and two fields can be mixed. The viewer keeps a roughness field and a harmonicity field and draws their mix.

**Tech Stack:** as today (Rust, Bevy 0.20.1, bevy_egui 0.43.1); no new dependencies.

**Spec:** `docs/harmonicity-design.md`

## Global Constraints

- Model steps and defaults exactly as in the spec: 12 overtones with weights `1 / i^0.75`, Gaussian blur of 6.83 cents, cosine similarity against a one-note template at 1200 positions, Kullback-Leibler divergence from flat in bits. Implemented afresh; credit Harrison and Pearce (`har18`, `hrep`, MIT) in source and README.
- Published check values, to within 0.005: pitch classes 0 4 7 give 0.9373149; 0 3 6 give 0.7225033.
- Blend cost = (1 - w) x roughness share + w x (1 - harmonicity share), each share taken over its own range in the region. w = 0 must give the present roughness picture and wells.
- The panel says the ends are published hearing models, the mix is this program's own, and the rescaling is a choice.
- The viewer's timbre drives both measures; the blur is fixed.
- Maths is tested; the picture is look work checked by screenshot. Every behaviour commit updates `CHANGELOG.md`. Work on `main`; no push.

## Review Focus

- One overtone, or roll-off at an end of its range: harmonicity must stay finite and the mix must not divide by a zero range.
- Slider at exactly 0 and exactly 1, and dragged: fields are not recomputed while only the blend changed; nothing rebuilds every frame.
- Stretched and odd timbres: the template follows the timbre.
- Unreadable or empty chord text with the slider above 0: empty strip, no panic.
- Stacked notes above the octave in the strip: harmonicity ignores register, roughness does not; both must still evaluate.

## Task 1: Harmonicity maths

**Files:** create `crates/chord-math/src/harmonicity.rs`; modify `lib.rs`, `roughness.rs`, root `Cargo.toml`, `CHANGELOG.md`.

**Produces:**

```rust
// harmonicity.rs
pub const BLUR_CENTS: f64 = 6.83;
pub fn published_timbre() -> Timbre;                    // 12 overtones, 1 / i^0.75
pub struct Harmonicity { /* one note's blurred spectrum compared with itself, on the pitch-class circle */ }
impl Harmonicity {
    pub fn new(t: &Timbre) -> Self;
    pub fn value(&self, semis: &[f64], positions: usize) -> f64;   // every voice, any register
    pub fn field(&self, n: usize, step: f64) -> Field;             // held voice at 0, wedge only
    pub fn probe(&self, notes: &[f64], steps: usize) -> Vec<(f64, f64)>;
}
// roughness.rs
impl Field {
    pub fn from_fn(n: usize, step: f64, value: impl FnMut(&[usize]) -> f64) -> Field;
    pub fn mix(rough: &Field, harmonic: &Field, w: f32) -> Field;  // values are costs in 0..=1
}
pub fn wells_with(field: &Field, exact: impl Fn(&[f64]) -> f64) -> Vec<Well>;
```

- [ ] Tests first (in `harmonicity.rs`): the two published values with `published_timbre()` and 1200 positions; unchanged when voices are swapped and when one voice moves 12 semitones; 4:5:6 scores above pitch classes 0 4 8; a one-overtone timbre gives a finite value; `field` samples equal `value` at the same points; `Field::mix` at w = 0 equals the roughness field's shares, at w = 1 equals one minus the harmonicity shares, and a field with zero range mixes without NaN. Existing roughness tests keep passing.
- [ ] Implement; `cargo test -p chord-math` passes.
- [ ] Mutation check: change the blur from 6.83 to 10; the published-values test must fail; restore.
- [ ] Commit `feat: harmonicity measure and mixable fields in chord-math`.

## Task 2: Measure slider in the viewer

**Files:** modify `crates/chord-space/src/rough.rs`, `ui.rs`, `state.rs`, `main.rs`, `CHANGELOG.md`.

- `RoughState` gains `blend: f32`, `remix: bool`, the two base fields and a `Harmonicity`; `--blend <0..1>` option. Timbre or voice-count changes recompute both base fields; a blend change only re-mixes, re-finds wells and redraws. Wells are refined on the exact mixed cost.
- Panel: Measure row with Roughness / Mix / Harmonicity buttons and a blend slider that applies on release; a note stating what the ends are, that the mix is this program's own, and that each measure is rescaled to its own range.
- Named chords and the selection read-out show roughness share and harmonicity share, whatever the slider says.
- Scale strip: the curve is the mixed cost of the stacked notes plus the probe voice, each measure rescaled over the strip's own range.
- [ ] Tests in `rough.rs`: with blend 0 the strip's dips for "C" are at the same pitches as before; with blend 1 "C" still gives a non-empty curve and no error; "Xq" empties it at any blend.
- [ ] Build; `cargo test -p chord-space` passes.
- [ ] Screenshots looked at: 3 and 4 voices at `--blend 0`, `0.5`, `1`; `--blend 1 --partials 1`; `--blend 1 --timbre stretched`; `--blend 0.5 --progression "Xq"`; default Chords view unchanged.
- [ ] Commit `feat: blend roughness with harmonicity in Roughness mode`.

## Task 3: Docs

- [ ] README (what harmonicity is, credit and licence, what the blend is and is not), CHANGELOG, design status, two or three screenshots in `media/`. Commit.
