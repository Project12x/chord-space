# Chord Space Viewer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A web page that shows N-voice chords (N = 2..6) as points in a space with one axis per voice, switchable between raw and folded views, with sound and progression paths.

**Architecture:** Pure maths and music-theory code live in two dependency-free scripts that run both in the browser and under Node's test runner. A view script draws points and paths with three.js; an app script wires the controls. All local scripts are classic scripts that attach one global each, so the page opens straight from disk; only three.js is imported as a module from a CDN by a small inline script in `index.html`.

**Tech Stack:** Plain JavaScript (no build step, no npm install), three.js from cdn.jsdelivr.net pinned to an exact version, Web Audio, `node --test`.

**Spec:** `docs/design.md`.

## Global Constraints

- Everything lives at the root of this repository (`D:/Code/chord-space`).
- No build step, no server, no installed dependencies. `index.html` must work when opened from disk.
- 12 equal steps per octave only. Pitches are MIDI numbers (60 = middle C); fractional values are legal in the maths.
- Distances drawn must equal voice movement: every projection is orthonormal, never scaled per axis. The one bent drawing (2-voice Mobius strip) says so on the page.
- When more dimensions exist than are drawn, the page states which are flattened.
- Before writing three.js calls, check the pinned version's official docs for `Points`, `BufferGeometry`, `LineSegments`, `Raycaster` and `OrbitControls` (Context7 is not signed in on this machine; use threejs.org docs and note that).
- Look: dark neutral background, one distinct colour per chord type. No purple-led palette.
- Phase: exploration. The fold and voice-leading maths is the durable part and gets real tests; the view is volatile and is checked by looking at it.
- Conventional commits; each behaviour commit updates `CHANGELOG.md` `[Unreleased]`.

## Review Focus

1. Garbage or empty progression text: the bad token is named under the box, the previous path stays, nothing throws.
2. A chord with more notes than the current voice count (Cmaj7 at 3 voices): reported as "needs 4 voices", not silently truncated.
3. Changing the voice count while a progression is loaded: the progression is re-read for the new count, or cleared with a message if it no longer fits.
4. Negative, very large and duplicated pitches in the fold (JavaScript `%` on negatives; unisons sit exactly on a mirror wall).
5. three.js fails to load (offline): the page shows a plain message instead of a blank view; first sound waits for a click (browser autoplay rule).

Tests for 1 and 2 are in Task 2, 4 in Task 1, 3 and 5 are manual checks in Task 4.

## Files

```
(repository root)
  index.html          page skeleton, import map, inline module that loads three and calls ChordApp.start
  style.css
  js/space.js         global ChordSpace: basis, fold, projection, point sets, voice leading, path sampling
  js/theory.js        global ChordTheory: note names, chord parsing, naming, type classification
  js/audio.js         global ChordAudio: playChord, playSequence
  js/view.js          global ChordView: three.js scene, points, path, picking
  js/app.js           global ChordApp: state, controls, wiring
  tests/space.test.js
  tests/theory.test.js
  README.md  CHANGELOG.md
```

Each `js/*.js` ends with `if (typeof module !== 'undefined') module.exports = X; else globalThis.X = X;`.

---

### Task 1: Space maths (`js/space.js`)

**Files:** Create `js/space.js`, `tests/space.test.js`, `README.md`, `CHANGELOG.md`, `.gitignore`.

**Interfaces (produces):**

- `basis(n) -> number[n][n]` Orthonormal rows. Row 0 is `1/sqrt(n)` in every slot (the transposition direction). Row k (1..n-1) is k ones then `-k` then zeros, divided by `sqrt(k(k+1))`.
- `fold(pitches) -> number[]` Canonical representative: reduce each pitch into [0,12) with a true modulo, sort ascending, then `floor(sum/12)` times move the top voice down an octave to the bottom. Result is sorted, spans at most 12, and sums to [0,12).
- `foldKey(pitches) -> string` `fold(...)` joined with commas, for identity checks.
- `coords(pitches, n, origin) -> number[n]` `basis(n)` applied to `pitches - origin`. Index 0 is transposition, 1..n-1 are chord quality.
- `foldedOrigin(n) -> number[]` The evenly spaced chord summing to 6: `6/n + 12*(i - (n-1)/2)/n`. Puts the centre of the folded shape at the origin.
- `rawRange(n) -> {low, high, sortedOnly}` n=2,3: 48..72, all orderings. n=4: 48..72, non-decreasing voicings only. n=5,6: 54..66, non-decreasing only.
- `rawOrigin(n) -> number[]` Every slot is the midpoint of `rawRange(n)`.
- `enumerate(n) -> number[][]` Every integer voicing allowed by `rawRange(n)`.
- `drawOrder(n) -> number[]` Which coordinate index goes to which drawn axis: n=2 `[1,0]` (x, y; z is 0), n=3 `[1,0,2]` (transposition vertical), n>=4 `[1,2,3,0,4,5].slice(0,n)` (first three drawn, the rest hidden, transposition is the first hidden one).
- `project(coordsVec, n, angles) -> [x,y,z]` Reorder by `drawOrder`, then for each hidden axis h and each drawn axis d apply a plane rotation by `angles[(h-3)*3+d]`, then keep the first three. `angles` has `3*(n-3)` entries for n>=4, none otherwise.
- `mobius(coordsVec) -> [x,y,z]` n=2 folded only. Angle `2*pi*sum/12` where sum is `coordsVec[0]*sqrt(2)+6`, half-twist, loop radius `12/pi`.
- `voiceLeading(a, b) -> {distance, moves}` Smallest total semitone movement from a to any octave and voice arrangement of b. Try every pairing of voices (n! at most 720); for each pair take the displacement reduced to [-6, 6]. `moves[i]` is the signed movement of `a[i]`.
- `samplePath(from, moves, n, steps = 24) -> number[][][]` Folded polylines: sample `from + t*moves`, fold each sample, take `coords` against `foldedOrigin`, and start a new polyline whenever the transposition coordinate jumps by more than `6/sqrt(n)`.

- [ ] **Step 1: Write the failing tests** in `tests/space.test.js` (`node:test`, `node:assert/strict`, tolerance 1e-9):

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

- [ ] **Step 2: Run** `node --test tests/` at the repository root. Expected: fails, `ChordSpace` not found.
- [ ] **Step 3: Implement** the functions above in `js/space.js`.
- [ ] **Step 4: Run** `node --test tests/`. Expected: all pass.
- [ ] **Step 5: Break it on purpose once:** change the fold's modulo to plain `%`, confirm the sign test fails, restore.
- [ ] **Step 6: Commit** `feat: chord space folding and voice-leading maths` (with README, CHANGELOG skeleton, `.gitignore`).

### Task 2: Music theory (`js/theory.js`)

**Files:** Create `js/theory.js`, `tests/theory.test.js`.

**Interfaces (produces):**

- `noteName(pitch) -> string` Sharps: `C C# D D# E F F# G G# A A# B`.
- `TYPES` Ordered table of `{id, label, intervals, colour}`. Three voices: major `0 4 7`, minor `0 3 7`, diminished `0 3 6`, augmented `0 4 8`, sus4 `0 5 7`, sus2 `0 2 7`. Four voices: dominant 7 `0 4 7 10`, major 7 `0 4 7 11`, minor 7 `0 3 7 10`, half-diminished `0 3 6 10`, diminished 7 `0 3 6 9`, minor-major 7 `0 3 7 11`, major 6 `0 4 7 9`, minor 6 `0 3 7 9`. Colours are the builder's pick within the look constraint; related types (major family, minor family, symmetric chords) get related hues.
- `classify(pitches) -> {id, label, root} | null` Matches the set of distinct pitch classes against `TYPES` in any transposition. Doubled notes are ignored, so C C E G at 4 voices is still major.
- `nameChord(pitches) -> string` `"C major"`, or the note names when `classify` is null.
- `parseChord(token, n) -> {pitches} | {error}` Accepts chord symbols (`C`, `Cm`, `Cdim`, `Caug`, `Csus4`, `Csus2`, `C7`, `Cmaj7`, `Cm7`, `Cm7b5`, `Cdim7`, `CmMaj7`, `C6`, `Cm6`, with `#` or `b` after the root) and bracketed note lists (`[C E G]`, `[60 64 67]`). Symbols are voiced upward from the root in the octave starting at 60. Fewer notes than n: double the root an octave up, then the fifth, and so on. More notes than n: `{error: "Cmaj7 needs 4 voices"}`. Unknown: `{error: "can't read \"Xq\""}`.
- `parseProgression(text, n) -> {chords: number[][], errors: string[]}` Splits on spaces, commas and bars outside brackets.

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

- [ ] **Step 2: Run** `node --test tests/`. Expected: theory tests fail.
- [ ] **Step 3: Implement** `js/theory.js`.
- [ ] **Step 4: Run** `node --test tests/`. Expected: all pass.
- [ ] **Step 5: Commit** `feat: chord parsing, naming and type table`.

### Task 3: View, sound and page (`index.html`, `style.css`, `js/audio.js`, `js/view.js`)

**Files:** Create the four files.

**Interfaces:**

- Consumes: `ChordSpace.*`, `ChordTheory.classify`, `ChordTheory.TYPES`.
- Produces:
  - `ChordAudio.playChord(pitches, seconds = 1.2)` and `ChordAudio.playSequence(chords, secondsEach = 1.0, onStep)`. One triangle oscillator per voice, 10 ms attack, exponential release, master gain 0.2. The audio context is created on first call.
  - `ChordView.create(THREE, OrbitControls, container) -> view` with:
    - `view.setPoints(points)` where each point is `{pitches, raw: [x,y,z], folded: [x,y,z], colour, size, dim}`
    - `view.setFold(t)` 0 = raw, 1 = folded; positions are the straight blend
    - `view.setPath(polylinesRaw, polylinesFolded, nodes)` drawn for the current fold end state; hidden while `t` is strictly between 0 and 1
    - `view.setHighlight(index | null)`
    - `view.onPick = (index) => {}` nearest point under the cursor on click, via `Raycaster` with a points threshold
    - `view.setGuides(kind)` thin outline of the folded shape: `'strip'`, `'prism'`, `'tetra'`, `'none'`
- `index.html`: layout from the spec's screen sketch (view left, panel right, stacked on narrow screens). Import map pins `three` and `three/addons/` to one exact jsdelivr version, confirmed against threejs.org's install page at build time. The inline module does `import * as THREE` and `OrbitControls`, then `ChordApp.start(THREE, OrbitControls)`; a `window.onerror`/import failure path replaces the view with "Couldn't load the 3D library. This page needs an internet connection the first time."

- [ ] **Step 1:** Write `index.html`, `style.css` and `js/audio.js`.
- [ ] **Step 2:** Write `js/view.js`: one `THREE.Points` with per-point colour and size attributes, a `LineSegments` for the path, small spheres for progression chords, orbit controls, resize handling.
- [ ] **Step 3: Check by looking.** Open the page with a temporary call that feeds `enumerate(3)` through `coords`/`project`: raw shows a cube of points standing on its corner; `setFold(1)` shows a triangular prism. Take one screenshot of each.
- [ ] **Step 4: Commit** `feat: 3D view and chord playback`.

### Task 4: App wiring (`js/app.js`)

**Files:** Create `js/app.js`; modify `index.html` (remove the temporary call), `README.md`, `CHANGELOG.md`.

**Interfaces:** Consumes everything above. Produces `ChordApp.start(THREE, OrbitControls)`.

State: `{n, fold, angles[], slice, colourBy, selected, progressionText}`.

- Voice count select 2..6: rebuilds points from `enumerate(n)`. Raw position: `project(coords(p, n, rawOrigin(n)), n, angles)`. Folded position: `project(coords(fold(p), n, foldedOrigin(n)), n, angles)`, or `mobius(...)` when n = 2. Colour and size from `classify`; unclassified points are small and dim.
- Raw | Folded toggle: animates `setFold` over 1.2 s.
- Transposition slider (n >= 4): "all" or 0..11; points whose folded sum is not the chosen value are dimmed. Colour toggle: by type, or by transposition (12 evenly spaced hues).
- Rotation sliders (n >= 4): one per entry of `angles`, labelled by the two axes they mix (for example "transposition into x"), plus a Tumble checkbox that advances them slowly.
- A line of text under the view states what is flattened: for example "4 voices: showing 3 of 4 directions. Transposition is hidden until you rotate it in." and for n = 2 folded "Strip is bent into a loop for display; distances along it are true."
- Click a point: highlight, play it (folded points play in close position from middle C), show notes and `nameChord`.
- Progression box and Play: `parseProgression`; errors listed under the box and the last good path kept. The first chord is placed as parsed; each later chord is `previous + voiceLeading(previous, next).moves`. Raw polyline is the straight segments; folded polylines come from `samplePath`. Per-step and total movement shown. Play steps through with `playSequence`, highlighting the current chord.
- Changing n re-parses the progression text for the new n; if any chord no longer fits, the path is cleared and the message says why.
- Starts at n = 3, folded, with `Dm G C` loaded.

- [ ] **Step 1:** Implement `js/app.js`.
- [ ] **Step 2: Run** `node --test tests/`. Expected: still all pass.
- [ ] **Step 3: Check by looking,** with a screenshot of each:
  - n = 3 folded: prism, augmented triads on the centre line, majors and minors in a ring around it; `Dm G C` path visible.
  - n = 4 folded: tetrahedron, diminished sevenths at the centre; `Dm7 G7 Cmaj7` shows movement 3 and 3.
  - n = 2 folded: Mobius loop. n = 5 and 6 draw and rotate without stalling.
  - Fold animation runs both ways.
- [ ] **Step 4: Manual checks from Review Focus:** type `Xq` (message, path kept); load `Cmaj7` at n = 3 (message); switch n with a progression loaded; block the CDN in dev tools and reload (plain message).
- [ ] **Step 5:** Update README (how to open, how to run tests, what each view shows) and CHANGELOG.
- [ ] **Step 6: Commit** `feat: chord space viewer controls and progressions`.
- [ ] **Step 7:** Ask the owner to open it, click around and listen. It is not called done until they have.

## Notes

- Screenshots from Tasks 3 and 4 are kept in `media/`. This folder has no gallery set up, so gallery intake is recorded as pending in the README until the project has a permanent home.
- Not in this version (from the spec): MIDI keyboard input, other tunings, saving progressions, links to other projects.
