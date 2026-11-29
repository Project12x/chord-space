# Chord Space

A desktop program (Rust and Bevy) for seeing musical chords as points in a
space with one axis per voice, for 2 to 6 voices. It switches between the raw
voice space and the folded space where octaves and voice order are identified,
so each chord appears once. Click a chord to hear it; type a progression to
see its path and how far the voices move.

![Three-voice folded view: a triangular prism with augmented triads down the centre](media/n3-folded.png)

## Run it

Needs Rust 1.97 or newer. The first build compiles Bevy and takes several
minutes; `target/` grows to a few GB.

```
cargo run -p chord-space
```

- Drag to orbit, right-drag to pan, scroll to zoom.
- **Voices** picks 2 to 6. **View** switches raw and folded, animated.
- Click a point to hear the chord and see its name.
- **Progression** takes chord symbols (`Dm7 G7 Cmaj7`) or note lists
  (`[C E G] [C F A]`), draws the path and shows the voice movement per step.
- For 4 or more voices only three directions fit on screen. The rotation
  sliders (or Tumble) turn the hidden ones into view, and the panel says which
  are hidden.

## What the shapes are

| Voices | Raw | Folded |
|---|---|---|
| 2 | flat grid | flat strip whose two orange ends are one edge joined with a flip (a Mobius strip) |
| 3 | 3D grid, transposition vertical | triangular prism; augmented triads on the centre line, major and minor around it |
| 4 | 4D grid projected to 3D | tetrahedron; transposition is the hidden fourth direction; diminished sevenths at the centre |
| 5, 6 | projected to 3D | 4- and 5-dimensional simplex prisms projected to 3D |

Every projection is a rigid rotation followed by dropping the hidden
directions, so distances in the drawn directions are true voice movement.
Raw view shows every ordering of voices for 2 and 3 voices and only
low-to-high voicings for 4 to 6 (every ordering would be too many points).

## Layout

- `crates/chord-math`: the geometry and chord parsing, no dependencies.
  `cargo test -p chord-math` runs its tests.
- `crates/chord-space`: the Bevy program.
- `docs/design.md`, `docs/plan.md`: what was decided and why.
- `media/`: screenshots taken while checking the build. They were made with
  `chord-space --screenshot <path>` plus `--voices`, `--view raw|folded`,
  `--progression`, `--angles`, `--colour transposition`. Gallery intake is
  pending: this project has no gallery configured yet.

## Not in this version

MIDI keyboard input, tunings other than 12 equal steps, saving progressions,
compute shaders (available through Bevy when a use for them appears).

No licence has been chosen yet.
