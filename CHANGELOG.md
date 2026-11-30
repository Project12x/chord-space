# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- Design and implementation plan for the chord space viewer (`docs/`). Built as
  a native Rust and Bevy program, not a web page, on the owner's decision: a
  web page was a barrier and Bevy keeps compute shaders available.
- `chord-math` library: folding a chord to its single position in the folded
  space, orthonormal display coordinates, rotation of hidden directions,
  smallest voice-leading between two chords, folded path sampling, chord
  symbol parsing and chord naming. It has no dependencies so another front
  end can reuse it. Tests were checked by breaking the fold and the voice
  pairing on purpose and confirming failures.
- The 2-voice folded view is planned as a flat strip with its glued ends
  marked, not a bent Mobius loop: the strip is wider than the loop is long,
  so bending it would distort distances, which the design rules out.
- `chord-space` program (Bevy 0.20): points for every chord with one colour
  per chord type, animated raw/folded switch, orbit camera, click to hear and
  name a chord, progression box with path, per-step voice movement and
  playback, transposition slice and rotation sliders for 4 or more voices,
  outline of the folded shape, and a note saying which directions are hidden.
  Picking is done by hand (nearest point to the cursor on screen) because the
  scene has up to 20,000 points. A `--screenshot` flag saves one frame and
  exits so each view can be checked without clicking through it.
- The panel no longer says distances in the folded view are simply "true".
  An independent review found that this fails across the join: C major and
  C augmented are one semitone apart but sit at opposite ends of the prism,
  because the two transposition ends are the same face. The notes now say
  so, the progression path already breaks there, and a test pins the case.
- Review fixes: the selection marker follows its point during the fold
  animation (both now use one eased value); a progression with unreadable
  text is no longer reported as "doesn't fit N voices" after a voice-count
  change; rotation angles given on the command line are wrapped so points
  and path cannot be drawn at different rotations; chord players are capped
  at six, because Bevy never removes them when there is no audio device.
- Design and build plan for a roughness landscape mode
  (`docs/roughness-design.md`, `docs/roughness-plan.md`). The owner approved
  the design; nothing is built yet. The owner wants chords, wells and scales seen as a
  scalar field of roughness over voice space. The formula's constants were
  read from Sethares' published code; a throwaway picture confirmed the
  wells land on the simple ratios before anything was designed.
- `chord-math::roughness`: roughness of any set of notes for a chosen
  timbre (Sethares' formula, implemented afresh from the published
  constants), the field over 2 to 4 voices with one held at middle C, its
  wells, and the curve a further voice feels against stacked chords with its
  dips. A chord's roughness is the sum over its pairs of voices, so every
  voice count is built from one two-voice table. Checked by swapping the
  formula's two exponent constants: four tests failed, then passed again
  once restored. Chords can now be parsed at their own size
  (`parse_chord_any`) so a triad is not padded to the view's voice count.
- Roughness mode in the viewer (`--mode roughness`, or the Mode row in the
  panel): the curve for 2 voices, a surface for 3 and a cloud of dots for 4,
  with the 12-note chords of the region shown on top and timbre controls
  that recompute the field. The Chords systems do not run while it is on
  screen. The 4-voice Level is the share of points drawn, smoothest first,
  not a share of the roughness range: the range is dominated by the peak
  where all voices crowd together, which left almost nothing visible.
  Entering the mode with 5 or 6 voices drops to 4 and says so.
- Wells in Roughness mode: pink markers (the 60 smoothest, largest first),
  click to hear and read off each interval with its nearest ratio and offset
  in cents, the nearest piano chord, and a list of the 12 smoothest. Wells
  that are only a unison or octave doubling are hidden by default. Sound in
  this mode uses the chosen timbre, so a well is heard with the overtones
  the field was computed from; Chords mode keeps its plain voice. The play
  queue now carries an optional overtone list for this.
- Scale strip in Roughness mode: the chords in the text box sound together
  (each at its own size, a shared note counted once) and a curve shows the
  roughness one more voice would feel across the octave. Every dip is
  drawn; those at least the "depth cut" times as deep as the deepest are
  marked, named with their offset in cents and playable, singly or as a
  scale. Known limit: when the extra voice lands exactly on a note already
  sounding in this octave, their matching overtones stop beating, which
  makes a sharp dip there. So the chords' own notes in this octave are
  always dips: with piano-tuned chords the strip mostly hands back their
  notes, and the dips between them are what the timbre adds.
- README section for Roughness mode, including what it does not claim, and
  four screenshots in `media/` (gallery intake still pending).
- Review fixes for Roughness mode: a dragged timbre slider now applies
  when it is let go (recomputing the field and wells on every frame of a
  drag stalled the view at 3 and 4 voices); notes of the stacked chords
  that sound above the strip's octave are drawn faint, since they need not
  have a dip; level 0 no longer builds an empty mesh; the wording of the
  scale strip's known limit was corrected.
- Named chords in Roughness mode: white rings and a panel list for the
  ratio chords and comparison piano chords from the owner's master list of
  named chords (that list is recalled from memory and unchecked, so the
  names are labels only). Each shows its roughness and whether it sits in a
  well or how far from one. With the default timbre the just major and
  minor triads and the harmonic seventh sit in wells; the piano major and
  minor triads are 0.16 and 0.18 semitones of movement from one, the piano
  augmented triad 0.41 and the diminished seventh 0.46.
- Design for a second measure, harmonicity, and a blend with roughness
  (`docs/harmonicity-design.md`), not yet approved or built. Roughness alone
  acts like a repulsion and leaves many shallow wells; harmonicity scores
  how strongly a chord points at one fundamental. The model's steps and
  defaults were read from its published code before designing.
- `chord-math::harmonicity`: Harrison and Pearce's harmonicity model (how
  strongly a chord's overtones point at one fundamental), implemented
  afresh from the logic of their MIT-licensed R code. Blurred spectra are
  compared in closed form so a chord can be scored between grid points.
  With overtones moved to whole cents, as the published code does, it
  reproduces the two published values to five decimal places; an
  independent re-implementation of the published array method confirmed
  that rounding is the whole difference. The viewer uses exact overtone
  places, which shifts those values by about 0.004. Checked by changing the
  blur: the published-values test failed, then passed once restored.
- Fields are now plain grids that any measure can fill, two fields can be
  mixed into one cost, and wells can be found on any field. The maths crate
  is compiled optimised in development builds.
- Measure control in Roughness mode: a slider from roughness to
  harmonicity, with buttons for the two ends and the middle. The curve,
  surface, cloud, wells, named-chord rings and scale strip all follow it,
  and the named-chord list and selection read-out always show both
  numbers. The roughness end is Sethares' formula and the harmonicity
  end is Harrison and Pearce's method applied to the chosen timbre (not
  their published spectrum); the mix between is this program's own, with each measure rescaled to its own range first,
  and the panel says so. Changing the blend mixes the two stored fields
  again without recomputing them. Only the 240 lowest wells are slid to
  their exact place; the rest stay on the grid, because sliding every
  minimum of a 4-voice field took several seconds. The panel scrolls in
  this mode, since it no longer fits the window.
- Review fixes for the blend: wells are slid between grid points using
  unclamped shares (a clamped share is flat below the lowest grid value, so
  a well whose floor lies under every grid point stayed stuck on the grid);
  the blend slider's value is taken up when it is let go, so the scale
  strip is no longer recomputed on every frame of a drag; and the wording
  about the slider's ends was corrected, since the harmonicity end uses the
  chosen timbre and not the published spectrum. Also stated: harmonicity
  scores a chord and its mirror image alike, so major equals minor.
- `chord-score`, a command-line program on top of `chord-math`, so
  programs in other languages can use the same maths as the viewer. `score`
  reads tone sets as JSON lines (semitones, cents, octaves, MIDI or hertz)
  and writes roughness and harmonicity for each; `wells` and `dips` give
  the wells of a field and the dips of the scale strip. The first output
  line states the timbre and settings, so results carry what made them. A
  wrong line gives an error line, never a crash, and lines and sets are
  capped in size. It brings the first outside dependencies, `serde` and
  `serde_json` (MIT or Apache-2.0), to this crate only; `chord-math` still
  has none. Chosen over a Python extension module (a build toolchain in the
  experiment suite for one caller) and over a second copy of the maths in
  Python (two copies drift).
- The well-finding for a mixed field and the mixing of strip curves moved
  from the viewer into `chord-math` (`mixed_wells`, `mix_curves`) so the
  viewer and the scorer share one copy. The viewer's picture is unchanged
  (a screenshot before and after is byte-identical).
- `tools/exp5_harmonicity.py` and its results in `outputs/exp5-harmonicity/`:
  the saved grids of the owner's Exp 5 (tones cooled on a lattice under a
  pair cost; Theory-Workbench, read-only) scored for harmonicity, to ask
  whether harmonicity comes out of a pair cost without being put in. The
  readings were fixed in `docs/scorer-design.md` before the first run.
  Found: three-note junctions of settled grids score about 0.32 bits above
  the same grids shuffled, in all 8 starts, for the hearing cost and for
  the physical kernel at low temperature; for the physical kernel the gain
  falls to 0.08 in the hottest runs. The stretched-timbre arm shows nothing
  against a harmonic template (-0.02 to +0.02) and the same 0.32 on its own
  stretched octave. The control kernel ("bump") shows 0.06 to 0.10.
  What this does not show: every pair of cells in a junction is a pair of
  neighbours with its own pair cost, so this says a pair cost is enough to
  produce harmonic sets, not whether anything collective acts beyond pairs.
  Exp 5's own verdicts for these grids are `CALIBRATION_PARTIAL` and
  `INCONCLUSIVE`, and this inherits that.
- The first run of that check was wrong and was corrected after an
  independent review. It pooled three-note and four-note junctions; settled
  grids' junctions are mostly threes and shuffled grids' mostly fours, and
  threes score higher whatever they are, so every arm came out "above" for
  that reason alone. The design had also misquoted Exp 5's junction rule
  (exactly three notes, not three or more). The corrections are listed at
  the top of the design.
- Scales can be saved, compared and counted (`chord-math::scale`, the
  viewer's strip window, and `chord-score dips --scl`, `dips --growing`,
  `compare`). "Save scale" writes the marked dips as a Scala `.scl` file in
  `scales/`, with comments recording the chords, measure and timbre, and
  never over an existing file. The closest named scales are listed from a
  built-in list worked out from ratios and equal divisions, or from any
  folder of `.scl` files (`--scales`). The Scala archive itself is not
  included: its pages state no licence or redistribution terms. The format
  rules were read from the format's own page on 2026-11-30. The file ends
  at 1200 cents whatever the timbre, because that is as far as the strip
  looks.
- The dip count as chords are stacked, with its expectation fixed
  beforehand in `docs/scale-export-design.md`: the owner's statement that
  more resonating connections leave fewer options predicted the count
  would fall. It did not; it rises or holds in every case tried
  (`outputs/dip-count/table.md`). Most of the rise is by construction: a
  note already sounding is always a dip, and with roughness alone nearly
  every marked dip is one, so that found scale is the chords' own notes.
  The viewer and `compare` now say how many found notes were already
  sounding, since a match made of them says only what the chords spell.
  Seen afterwards and not a tested claim: dips away from sounding notes
  fall as chords from one key are stacked and do not for distant keys.
- Review fixes for the above: a match now gives where the named scale's
  own first note sits (the first version printed the wrong note); the two
  ends of the octave count as one note; a found scale that does not repeat
  at the octave is refused instead of folded; a list of dips no longer has
  an unfound first note counted as found; `.scl` files are read through a
  size cap and one unlistable folder entry no longer stops the rest.
- `Cargo.lock` is committed although the machine's global ignore lists it:
  this is a program, and Bevy's API moves between versions.
