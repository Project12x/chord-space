# Chord Space Viewer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A desktop program that shows N-voice chords (N = 2..6) as points in a space with one axis per voice, switchable between raw and folded views, with sound and progression paths.

**Architecture:** A Cargo workspace with two crates. `chord-math` is pure Rust with no dependencies and holds the folding, projection, voice-leading and music-theory code with its tests. `chord-space` is the Bevy program that draws points and paths, plays sound and hosts the controls; it only calls `chord-math`.

**Tech Stack:** Rust 1.99, Bevy 0.20.1, bevy_egui 0.43.1, bevy_panorbit_camera 0.36.0, `cargo test`.

**Spec:** `docs/design.md`.

Revised 2026-11-29 from a three.js web page to Bevy on the owner's decision. The behaviour, the maths and the test values are unchanged; where a test below is still written in JavaScript notation, the same names and values are implemented as Rust `#[test]` functions.

## Global Constraints

- Work on `main` (owner choice). Commit per task; do not push without being asked.
- 12 equal steps per octave only. Pitches are MIDI numbers as `f64` (60 = middle C); fractional values are legal in the maths.
- Distances drawn must equal voice movement: every projection is orthonormal, never scaled per axis. The one bent drawing (2-voice Mobius strip) says so on screen.
- When more dimensions exist than are drawn, the panel states which are flattened.
- Bevy 0.20 is newer than the builder's memory: read the crate's own `examples/` and source in the Cargo registry before using an API. Context7 is not signed in on this machine.
- Disk: D: has about 41 GiB free and C: about 9 GiB. Build output stays in `target/` on D:, budget 10 GiB; stop and report if it passes that. Dependencies are built without debug info to keep it small. One build tree only.
- Look: dark neutral background, one distinct colour per chord type. No purple-led palette.
- Phase: exploration. The fold and voice-leading maths is the durable part and gets real tests; the view is volatile and is checked by looking at it.
- Conventional commits; each behaviour commit updates `CHANGELOG.md` `[Unreleased]`.

## Review Focus

1. Garbage or empty progression text: the bad token is named under the box, the previous path stays, nothing panics.
2. A chord with more notes than the current voice count (Cmaj7 at 3 voices): reported as "needs 4 voices", not silently truncated.
3. Changing the voice count while a progression is loaded: the progression is re-read for the new count, or cleared with a message if it no longer fits.
4. Negative, very large and duplicated pitches in the fold (remainder of negatives; unisons sit exactly on a mirror wall).
5. No audio device: the program still runs and draws; clicking a chord does not panic.

Tests for 1 and 2 are in Task 2, 4 in Task 1; 3 and 5 are manual checks in Task 4.

## Files

```
Cargo.toml                       workspace, shared profiles
crates/chord-math/src/lib.rs     re-exports
crates/chord-math/src/space.rs   basis, fold, projection, point sets, voice leading, path sampling (+ tests)
crates/chord-math/src/theory.rs  note names, chord parsing, naming, type table (+ tests)
crates/chord-space/src/main.rs   app setup, camera, light, plugins, --screenshot flag
crates/chord-space/src/state.rs  ViewState resource and derived point data
crates/chord-space/src/points.rs point entities, fold animation, colours, picking
crates/chord-space/src/path.rs   progression path and shape guides (gizmo lines)
crates/chord-space/src/audio.rs  chord synthesis and playback
crates/chord-space/src/ui.rs     egui side panel
README.md  CHANGELOG.md
```

---

### Task 1: Space maths (`crates/chord-math/src/space.rs`)

**Interfaces (produces),** all `pub fn` in `chord_math::space`:

- `basis(n: usize) -> Vec<Vec<f64>>` Orthonormal rows. Row 0 is `1/sqrt(n)` in every slot (the transposition direction). Row k (1..n-1) is k ones then `-k` then zeros, divided by `sqrt(k(k+1))`.
- `fold(pitches: &[f64]) -> Vec<f64>` Canonical representative: reduce each pitch into [0,12) with `rem_euclid`, sort ascending, then `floor(sum/12)` times move the top voice down an octave to the bottom. Result is sorted, spans at most 12, and sums to [0,12).
- `fold_key(pitches: &[f64]) -> String` `fold` rounded to 6 places and joined with commas.
- `coords(pitches: &[f64], origin: &[f64]) -> Vec<f64>` `basis(n)` applied to `pitches - origin`. Index 0 is transposition, 1..n-1 are chord quality.
- `folded_origin(n) -> Vec<f64>` The evenly spaced chord summing to 6: `6/n + 12*(i - (n-1)/2)/n`.
- `raw_range(n) -> RawRange { low: i32, high: i32, sorted_only: bool }` n=2,3: 48..=72, all orderings. n=4: 48..=72, non-decreasing only. n=5,6: 54..=66, non-decreasing only.
- `raw_origin(n) -> Vec<f64>` Every slot is the midpoint of `raw_range(n)`.
- `enumerate(n) -> Vec<Vec<i32>>` Every integer voicing allowed by `raw_range(n)`.
- `draw_order(n) -> Vec<usize>` n=2 `[1,0]`, n=3 `[1,0,2]` (transposition vertical), n>=4 `[1,2,3,0,4,5]` cut to n (first three drawn, transposition is the first hidden one).
- `project(coords: &[f64], angles: &[f64]) -> [f64; 3]` Reorder by `draw_order`, then for each hidden axis h and each drawn axis d rotate in that plane by `angles[(h-3)*3+d]`, then keep the first three. `angles` has `3*(n-3)` entries for n>=4, none otherwise.
- `mobius(coords: &[f64]) -> [f64; 3]` n=2 folded only. Angle `2*pi*sum/12` with `sum = coords[0]*sqrt(2)+6`, half-twist, loop radius `12/pi`.
- `voice_leading(a: &[f64], b: &[f64]) -> VoiceLeading { distance: f64, moves: Vec<f64> }` Smallest total semitone movement from a to any octave and voice arrangement of b. Try every pairing of voices (n! at most 720); for each pair take the displacement reduced to [-6, 6].
- `sample_path(from: &[f64], moves: &[f64], steps: usize) -> Vec<Vec<Vec<f64>>>` Folded polylines of coordinate vectors: sample `from + t*moves`, fold, take `coords` against `folded_origin`, and start a new polyline whenever the transposition coordinate jumps by more than `6/sqrt(n)`.

- [ ] **Step 1: Write the failing tests** as `#[cfg(test)]` in `space.rs` (tolerance 1e-9); names and values as below:

```js
test('basis is orthonormal for n = 2..6')            // B * B^T is the identity
test('fold ignores octave, order and sign', () => {
  const k = foldKey([0, 4, 7]);
  assert.equal(foldKey([64, 79, 60]), k);
  assert.equal(foldKey([-8, -5, -12]), k);
  assert.equal(foldKey([127, 124, 120]), k);
});
test('fold result is sorted, spans <= 12, sums to [0,12)') // every multiset of 3 and 4 pitch classes
test('fold keeps unisons', () => assert.deepEqual(fold([60, 60, 67]), [-5, 0, 0]));
test('folded chord counts', () => {                  // distinct foldKey over all pitch-class tuples
  assert.equal(count(2), 78); assert.equal(count(3), 364); assert.equal(count(4), 1365);
});
test('augmented triads share quality coordinates and sit at the centre', () => {
  // coords of [0,4,8],[1,5,9],[2,6,10],[3,7,11] against foldedOrigin(3):
  // indexes 1 and 2 are 0 for all four; index 0 values are four distinct numbers sqrt(3) apart
});
test('diminished sevenths sit at the centre for n = 4')   // quality coords of [0,3,6,9] are all 0
test('voice leading distances', () => {
  assert.equal(voiceLeading([60,64,67],[60,63,67]).distance, 1);   // C to Cm
  assert.equal(voiceLeading([60,64,67],[65,68,72]).distance, 2);   // C to Fm
  assert.equal(voiceLeading([62,65,69,72],[67,71,74,77]).distance, 3); // Dm7 to G7
  assert.equal(voiceLeading([67,71,74,77],[60,64,67,71]).distance, 3); // G7 to Cmaj7
});
test('voice leading moves land on the target chord')  // foldKey(a + moves) === foldKey(b)
test('drawn distance equals movement inside the folded shape', () => {
  // C to Cm: distance between their coords is 1 (one voice, one semitone)
});
test('project preserves length with zero angles when hidden coordinates are 0, and for any angles when n = 4 is rotated back')
test('samplePath: C to Cm is one polyline; C to Db (all voices +1) breaks into two')
test('enumerate sizes', () => {
  assert.equal(enumerate(2).length, 625); assert.equal(enumerate(3).length, 15625);
  assert.equal(enumerate(4).length, 20475); assert.equal(enumerate(5).length, 6188);
  assert.equal(enumerate(6).length, 18564);
});
```

- [ ] **Step 2: Run** `cargo test -p chord-math`. Expected: fails to compile or fails, functions missing.
- [ ] **Step 3: Implement** the functions above.
- [ ] **Step 4: Run** `cargo test -p chord-math`. Expected: all pass.
- [ ] **Step 5: Break it on purpose once:** change the fold's `rem_euclid` to plain `%`, confirm the sign test fails, restore.
- [ ] **Step 6: Commit** `feat: chord space folding and voice-leading maths` (with workspace `Cargo.toml`).

### Task 2: Music theory (`crates/chord-math/src/theory.rs`)

**Interfaces (produces),** in `chord_math::theory`:

- `note_name(pitch: i32) -> &'static str` Sharps: `C C# D D# E F F# G G# A A# B`.
- `TYPES: &[ChordType]` with `ChordType { id, label, intervals: &[i32], colour: [f32; 3] }`. Three voices: major `0 4 7`, minor `0 3 7`, diminished `0 3 6`, augmented `0 4 8`, sus4 `0 5 7`, sus2 `0 2 7`. Four voices: dominant 7 `0 4 7 10`, major 7 `0 4 7 11`, minor 7 `0 3 7 10`, half-diminished `0 3 6 10`, diminished 7 `0 3 6 9`, minor-major 7 `0 3 7 11`, major 6 `0 4 7 9`, minor 6 `0 3 7 9`. Colours are the builder's pick within the look constraint.
- `classify(pitches: &[i32]) -> Option<Classified { type_index: usize, root: i32 }>` Matches the set of distinct pitch classes against `TYPES` in any transposition; doubled notes are ignored. Where two entries share a pitch-class set (C6 and Am7, Csus2 and Gsus4), the earlier table entry wins.
- `name_chord(pitches: &[i32]) -> String` `"C major"`, or the note names when unclassified.
- `parse_chord(token: &str, n: usize) -> Result<Vec<i32>, String>` Chord symbols (`C`, `Cm`, `Cdim`, `Caug`, `Csus4`, `Csus2`, `C7`, `Cmaj7`, `Cm7`, `Cm7b5`, `Cdim7`, `CmMaj7`, `C6`, `Cm6`, with `#` or `b` after the root) and bracketed note lists (`[C E G]`, `[60 64 67]`). Symbols are voiced upward from the root in the octave starting at 60. Fewer notes than n: double the root an octave up, then the next chord tones in order. More notes than n: `Err("Cmaj7 needs 4 voices")`. Unknown: `Err("can't read \"Xq\"")`.
- `parse_progression(text: &str, n: usize) -> Progression { chords: Vec<Vec<i32>>, errors: Vec<String> }` Splits on spaces, commas and bars outside brackets.

- [ ] **Step 1: Write the failing tests:**

```js
test('parses symbols', () => {
  assert.deepEqual(parseChord('C', 3).pitches, [60, 64, 67]);
  assert.deepEqual(parseChord('F#m', 3).pitches, [66, 69, 73]);
  assert.deepEqual(parseChord('Bbmaj7', 4).pitches, [70, 74, 77, 81]);
  assert.deepEqual(parseChord('C', 4).pitches, [60, 64, 67, 72]);
});
test('parses note lists', () => {
  assert.deepEqual(parseChord('[C E G]', 3).pitches, [60, 64, 67]);
  assert.deepEqual(parseChord('[60 63 67]', 3).pitches, [60, 63, 67]);
});
test('too many notes is an error', () => assert.equal(parseChord('Cmaj7', 3).error, 'Cmaj7 needs 4 voices'));
test('garbage is reported, not thrown', () => {
  const r = parseProgression('Dm7 Xq G7 ,, ', 4);
  assert.equal(r.chords.length, 2); assert.equal(r.errors.length, 1);
  assert.deepEqual(parseProgression('', 4), { chords: [], errors: [] });
});
test('names', () => {
  assert.equal(nameChord([64, 67, 72]), 'C major');
  assert.equal(nameChord([60, 60, 64, 67]), 'C major');
  assert.equal(nameChord([62, 65, 68, 71]).endsWith('diminished 7'), true);
  assert.equal(nameChord([60, 61, 62]), 'C C# D');
});
test('every TYPES entry round-trips through classify in all 12 transpositions')
```

- [ ] **Step 2: Run** `cargo test -p chord-math`. Expected: theory tests fail.
- [ ] **Step 3: Implement** `theory.rs`.
- [ ] **Step 4: Run** `cargo test -p chord-math`. Expected: all pass.
- [ ] **Step 5: Commit** `feat: chord parsing, naming and type table`.

### Task 3: Program skeleton, points and sound (`crates/chord-space`)

**Consumes:** everything in `chord_math`.

- `state.rs`: `ViewState { n, fold_target, fold_t, angles, slice: Option<u8>, colour_by, selected: Option<usize>, progression_text, tumble }` as a Bevy resource; `PointData { pitches, raw: Vec3, folded: Vec3, type_index: Option<usize>, sum_class: u8 }` rebuilt when `n` or `angles` change.
- `points.rs`: one entity per point sharing a single low-poly sphere mesh, with one unlit material per colour (so Bevy batches them). Position is the straight blend of `raw` and `folded` by `fold_t`. Unclassified points are small and dim. Picking is done by hand: cursor ray from the camera, nearest point within a screen-space threshold, ignored when the cursor is over the panel.
- `audio.rs`: `play_chord(pitches, seconds)` synthesises a short buffer (one soft sine-plus-overtone voice per note, 10 ms attack, exponential release, peak 0.2) and plays it through Bevy audio. With no audio device it does nothing.
- `main.rs`: window "Chord Space", dark clear colour, orbit camera, and a `--screenshot <path>` flag that saves one frame after the scene settles and exits (used for checks).

- [ ] **Step 1:** Read the Bevy 0.20 examples for 3D setup, audio, gizmos, screenshots and the bevy_egui and panorbit examples; note the API names used.
- [ ] **Step 2:** Implement the four files with n = 3 hard-wired.
- [ ] **Step 3: Check by looking.** `cargo run -p chord-space -- --screenshot media/task3-folded.png`: a triangular prism of points; and the raw cube standing on its corner.
- [ ] **Step 4: Commit** `feat: Bevy viewer skeleton with points and chord playback`.

### Task 4: Controls, paths and guides (`ui.rs`, `path.rs`)

- Panel (egui, right side): voice count 2..6; Raw | Folded toggle animating `fold_t` over 1.2 s; transposition slice "all" or 0..11 (n >= 4) dimming the rest; colour by type or by transposition (12 evenly spaced hues); one rotation slider per entry of `angles` labelled by the two axes it mixes, plus Tumble; selected chord notes and `name_chord`; progression box with Play, errors listed under it, per-step and total movement.
- A line of text states what is flattened, for example "4 voices: showing 3 of 4 directions. Transposition is hidden until you rotate it in." and for n = 2 folded "Strip is bent into a loop for display; distances along it are true."
- Click a point: highlight, play (folded points play in close position from middle C), show its name.
- Progression: first chord placed as parsed; each later chord is `previous + voice_leading(previous, next).moves`. Raw path is straight segments; folded path comes from `sample_path`. Play steps through, highlighting the current chord. A bad progression keeps the last good path.
- Changing n re-parses the progression text; if a chord no longer fits, the path is cleared and the message says why.
- Guides: thin outline of the folded shape (strip, prism, tetrahedron) when folded.
- Starts at n = 3, folded, with `Dm G C` loaded.

- [ ] **Step 1:** Implement.
- [ ] **Step 2: Run** `cargo test -p chord-math`. Expected: still all pass.
- [ ] **Step 3: Check by looking,** with a screenshot of each: n = 3 folded (prism, augmented triads on the centre line, path visible); n = 4 folded (tetrahedron, diminished sevenths at the centre, `Dm7 G7 Cmaj7` shows 3 and 3); n = 2 folded (Mobius loop); n = 5 and 6 draw and rotate without stalling; raw views.
- [ ] **Step 4: Manual checks from Review Focus.**
- [ ] **Step 5:** Update README (how to build and run, what each view shows) and CHANGELOG.
- [ ] **Step 6: Commit** `feat: chord space controls, progressions and guides`.
- [ ] **Step 7:** Ask the owner to run it, click around and listen. It is not called done until they have.

## Notes

- Screenshots from Tasks 3 and 4 are kept in `media/`. This project has no gallery set up yet, so gallery intake is recorded as pending in the README.
- Not in this version (from the spec): MIDI keyboard input, other tunings, saving progressions, links to other projects, compute shaders.
