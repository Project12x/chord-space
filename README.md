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

## Roughness mode

![Three-voice roughness surface with wells marked in pink and the scale strip below](media/rough-n3.png)

**Mode: Roughness** in the panel (or `--mode roughness`) shows a different
picture of the same space: how rough each chord sounds for a chosen timbre.

- **What is measured.** Two tones close in pitch beat against each other.
  Summing that over every pair of overtones gives one roughness number for
  any set of notes (Sethares' fit to the Plomp-Levelt curve, constants from
  his published `dissmeasure.m`; implemented afresh, no code copied).
- **The region.** One voice is held at middle C. The other voices range over
  the octave above it, low to high. 2 voices give a curve, 3 a surface, 4 a
  block drawn as dots: **Level** is the share of points drawn, smoothest
  first. 5 and 6 voices are not shown in this mode.
- **Wells** (pink) are the local minima: where the overtones line up.
  Click one to hear it with the chosen timbre and to read each interval,
  its nearest simple ratio and the offset in cents. The coloured dots are
  the piano chords, which mostly sit beside the wells, not in them.
- **Measure** blends roughness with a second measure, harmonicity: how
  strongly a chord's overtones, taken together, point at one fundamental
  (Harrison and Pearce's model, built on Milne's; implemented afresh from
  the logic of their MIT-licensed R packages `har18` and `hrep`, copyright
  2018 Peter M. C. Harrison, and checked against their published values).
  Harmonicity scores the chord as a whole and ignores register; roughness
  is a sum over pairs of voices and depends on register. It also scores a
  chord and its mirror image alike, so a major triad and a minor triad get
  the same number. The slider's harmonicity end is their method applied to
  the timbre chosen here, not their published spectrum (12 overtones
  weighted 1/i^0.75, with which this code reproduces their values). The
  mix between the two ends is this program's own: each measure is rescaled to its own range before adding,
  and a different rescaling would move the mixed wells.
- **Named chords** (white rings, listed in the panel): a few chords known
  by ratio, such as 4:5:6 and 4:5:6:7, and piano chords for comparison,
  each with its roughness and its distance from the nearest well.
- **Timbre** changes the wells: harmonic, odd overtones only, or a
  stretched octave, with the number of overtones and their roll-off.
- **Scale strip** (bottom left): the chords in the box sound together, and
  the curve is the roughness one more voice would feel across the octave.
  Marked dips are the scale; "depth cut" sets how deep a dip must be.

What it does not claim: both measures are models of hearing, not of
physics, and neither is a ranking of chords. Roughness favours wide
spacing, so the major triad is a well but not the deepest; harmonicity
favours stacked fifths and fourths over the major triad. And in the
scale strip, when the extra voice lands exactly on a note already sounding
in that octave, their matching overtones stop beating, so the chords' own
notes there are always dips.

Extra flags for screenshots: `--mode roughness`, `--timbre
harmonic|odd|stretched`, `--partials <1-12>`, `--level <0-1>`, `--blend <0-1>`.

## Scoring from the command line

`chord-score` gives other programs the same numbers the viewer shows.

```
cargo build -p chord-score --release
echo {"pitches":[0,4,7]} | target/release/chord-score score
target/release/chord-score wells --voices 3 --blend 0.5
target/release/chord-score dips --notes 7,11,14
target/release/chord-score dips --chords "C F G" --scl cfg.scl
target/release/chord-score dips --chords "C F G" --growing
target/release/chord-score compare --chords "C F G" --blend 0.5
target/release/chord-score compare --scl cfg.scl --scales path/to/scl
target/release/chord-score help
```

`score` takes one tone set per line as JSON: `pitches`, an optional `unit`
(`semitones`, `cents`, `octaves`, `midi` or `hz`), an optional `ref_hz` that
says what 0 means (middle C if absent), and an optional `id` that is written
back. The first output line states the timbre and settings; then there is
one line per input line, with an `error` field for a line that is wrong.

### Saving and comparing the scale

The strip window's **Save scale** button, and `dips --scl`, write the
marked dips as a Scala `.scl` file (cents above middle C, ending at the
octave), with comments recording what produced it. The viewer saves into
`scales/` in the folder it is run from and never overwrites.

Under the strip, and from `compare`, the closest named scales are listed:
how many found notes fit within 15 cents, how many of the named scale's
notes were found, and the average miss. Octaves are set aside and every
note of a named scale is tried as the start, so a scale and its modes are
one entry. The built-in list is small and worked out from ratios and equal
divisions; `--scales <folder>` adds any `.scl` files, such as the Scala
archive, which is not included here because its pages state no licence.

Read a match with care: a note already sounding is always a dip, so a
found scale made of the chords' own notes matches whatever those notes
spell. C F G stacked spell C major. The listing says how many found notes
were already sounding.

### Dips as chords are stacked

The strip also counts its dips after the first chord, the first two, and
so on (`dips --growing`, `tools/dip_count.py`, results in
`outputs/dip-count/table.md`). The expectation, fixed beforehand, was that
the count would fall as more notes sound. It rises or holds, mostly
because each sounding note adds a dip by construction. Dips away from
sounding notes do fall when the chords come from one key, and not when
they come from distant keys; that was noticed afterwards and is not a
tested claim.

### What it has been used for

`tools/exp5_harmonicity.py` scores the saved grids of the owner's Exp 5
(tones on a lattice, cooled under a pair cost) to ask whether harmonicity
comes out without being put in. Results are in `outputs/exp5-harmonicity/`
(`table.md`, `figure.png`, `results.json`); the readings were fixed
beforehand in `docs/scorer-design.md`, which also lists what had to be
corrected after the first run.

Three-note junctions in settled grids score about 0.32 bits above the same
grids shuffled, for both the hearing cost and the physical kernel at low
temperature. The stretched-timbre arm shows nothing against a harmonic
template and the same 0.32 on its own stretched octave. This says a pair
cost is enough to produce harmonic sets. It does not say whether anything
collective acts beyond pairs, because every pair of cells in a junction
already has its own pair cost; and Exp 5's own verdicts for these grids
are partial and inconclusive.

## Layout

- `crates/chord-math`: the geometry and chord parsing, no dependencies.
  `cargo test -p chord-math` runs its tests.
- `crates/chord-space`: the Bevy program.
- `crates/chord-score`: the command-line scorer.
- `tools/`: analysis scripts that call the scorer. `outputs/`: their results.
- `docs/design.md`, `docs/plan.md`: what was decided and why.
  `docs/roughness-design.md`, `docs/roughness-plan.md`: the same for
  Roughness mode. `docs/harmonicity-design.md`, `docs/scorer-design.md`,
  `docs/scale-export-design.md`: the later additions, each with what was
  corrected after review.
- `media/`: screenshots taken while checking the build. They were made with
  `chord-space --screenshot <path>` plus `--voices`, `--view raw|folded`,
  `--progression`, `--angles`, `--colour transposition`. Gallery intake is
  pending: this project has no gallery configured yet. That includes the
  Roughness pictures added 2026-11-29: `rough-n2.png`, `rough-n3.png`,
  `rough-n4.png` (level 0.04), `rough-stretched.png` (stretched timbre),
  `rough-named-n3.png` and `rough-named-n4.png` (named chords listed),
  `blend-n3-half.png`, `blend-n3-harmonicity.png` and `blend-n4-half.png`
  (the Measure slider at 0.5, 1 and 0.5). Also pending:
  `outputs/exp5-harmonicity/figure.png`, `scale-strip-cfg-rough.png` and
  `scale-strip-cfg-half.png` (the strip window with its new lines, blend 0
  and 0.5; all 2026-11-30).

## Not in this version

MIDI keyboard input, saving progressions, the folded view and 5 or 6 voices
in Roughness mode, and a smooth shader-drawn volume for the 4-voice field
(planned as the next stage; today it is a cloud of dots).

No licence has been chosen yet.
