# Chord Space viewer: design

Date: 2026-11-28. Status: awaiting owner approval.

## Intent

See musical chords as points in a space with one axis per voice, in 2 to 6
voices, and watch a progression as a path through it. The owner asked for
"musical chords in an n dimensional space based on voices" and chose the
switchable raw/folded viewer. The purpose (exploring harmony by eye and ear)
is my assumption, not something the owner stated.

## Goals

- N voices selectable, 2 to 6. A chord is one point; coordinates are the
  pitches of its voices.
- Two views of the same points, with an animated transition between them:
  - Raw: axes are voice 1..N pitch. Register and voicing are visible; the
    same chord appears at many points.
  - Folded: octaves and voice order are identified, so each chord appears
    once.
- Click a point to hear it and see its notes and name.
- Enter a progression (chord names or note lists) and see it drawn as a path,
  with each step's total voice movement shown; play it back.

## Non-goals (this version)

- MIDI keyboard input, tunings other than 12 equal steps, saving or sharing
  progressions, integration with other projects. All are natural later steps.

## Anti-goals

- A pretty shape that is mathematically wrong. Distances in the picture must
  correspond to how far the voices move.
- Hiding the projection: when more dimensions exist than are drawn, the page
  says which ones are being flattened.

## Approaches considered

1. Raw voice space only. Most literal; structure is buried in duplicates.
2. Folded space only. Shows the structure; loses register and is hard to read
   cold.
3. Both, switchable, with the fold animated. **Chosen by the owner.** The fold
   is what explains the raw space.

## How each voice count is drawn

| Voices | Raw | Folded |
|---|---|---|
| 2 | flat grid | Mobius strip, drawn flat with its two joined ends marked (bending it into a loop would distort distances: the strip is wider than the loop is long) |
| 3 | 3D grid | twisted triangular prism: augmented triads on the centre line, major and minor around it, the ends glued with a one-third turn |
| 4 | 4D grid, rotated and projected to 3D | tetrahedron-shaped slice in 3D; the fourth dimension is transposition, scrubbed with a slider and shown as colour. Diminished sevenths at the centre |
| 5, 6 | projected to 3D with rotation controls | slice projected to 3D, transposition on the slider |

In folded view, the direction along the "all voices move together" line is
transposition; the slice across it shows chord quality. For 4+ voices the
viewer offers rotation in the hidden planes so you can turn the 4D object, not
just orbit the 3D shadow.

## Screen

```
+--------------------------------------------------+-----------------+
|                                                  | Voices  [3 v]   |
|                                                  | View  Raw|Folded|
|              3D view (drag to orbit)             | Transpose  --o--|
|      points = chords, coloured by chord type     | 4D rotate --o-- |
|      line = current progression                  |-----------------|
|                                                  | Selected: C E G |
|                                                  | C major         |
|                                                  |-----------------|
|                                                  | Progression     |
|                                                  | [Dm7 G7 Cmaj7 ] |
|                                                  | [Play]  move: 4 |
+--------------------------------------------------+-----------------+
```

## Stack (owner decision, 2026-11-29)

The owner chose a native desktop program over a web page ("it doesnt have to
be a webpage ... i feel like it would be a barrier") and asked for WebGPU-class
graphics "so that we at least get compute shaders if needed", then picked Bevy.

- Rust, Bevy 0.20 (wgpu: Vulkan or DX12 on this machine). Compute shaders are
  available in WGSL; this version does not need one.
- Verified on crates.io 2026-11-29: bevy 0.20.1 (MIT OR Apache-2.0),
  bevy_egui 0.43.1 (MIT, needs bevy 0.20), bevy_panorbit_camera 0.36.0
  (MIT OR Apache-2.0, needs bevy 0.20 and bevy_egui 0.43). rustc 1.99.1.
- Rejected: three.js in a browser (the first plan; a web page is not wanted),
  three.js WebGPU in a desktop shell (still web code), raw WebGPU or
  JUCE + ghostsun (camera, picking and lines by hand for the same picture).

## My calls (not owner decisions; say if any is wrong)

- The maths is a separate small Rust library with no dependencies, so it can
  be reused by another front end.
- Side panel drawn with egui; orbit camera from bevy_panorbit_camera; sound
  through Bevy's own audio.
- Points shown are the chords of the 12-note scale; common chord types are
  coloured and labelled, the rest are small and dim.
- Raw view covers a limited pitch range (two octaves; one octave for 5 and 6
  voices) so the point count stays drawable.
- Look: dark neutral background with one distinct colour per chord type. My
  own pick, not a set direction.
- MIDI keyboard input stays out of this version.

## Left to the builder

Exact projection maths for 5 and 6 voices, point budgets, synth voice, chord
name parsing coverage, how points are drawn.

## Checks

- Unit checks of the folding maths: every transposition, octave shift and
  reordering of a chord lands on the same folded point; known neighbours
  (C major to C minor, one semitone) are the expected distance apart.
- Then looking at it: the 3-voice prism and 4-voice tetrahedron match the
  published shapes.
