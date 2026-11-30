# Roughness landscape: design

Date: 2026-11-29. Status: approved by the owner 2026-11-29; stage 1 built the same day.

Changed while building (my calls): the 4-voice Level is the share of grid
points drawn, smoothest first, not a roughness threshold, because the
field's range is dominated by the peak where the voices crowd together;
wells are solid pink dots, the 60 smoothest; the scale strip is a window at
the bottom left. Found while building: when the probe voice lands exactly
on a stacked note inside its octave, their matching overtones stop beating,
so those notes are always dips of the scale strip.

## Intent

The owner wants to see "how chords stack in 4d space to create a scale in a
particular harmonic space", thought of as "a quantized field theory of
roughness". Agreed starting point, in the owner's words: "a scalar landscape
with discrete minima", where "the four dimensions are four voices i think".
Asked whether the subject is the whole field or the wells and the scale that
falls out of them, the owner said "both or either".

Why the owner wants it has not been stated. My assumption: to see where
scales come from when the only inputs are a timbre and the roughness between
overtones, as a first step toward a fuller field picture.

## What it shows

- **The field.** For a chosen timbre, a roughness number at every point of
  voice space, on a fine grid between the piano notes.
- **The wells.** The local minima of that field: the discrete places where a
  chord sits still. Each has a depth, so the wells form a ladder of levels.
- **The scale.** Chords the user stacks, and the roughness a further voice
  would feel against all of them as it sweeps an octave. The dips of that
  curve are the scale.

## Goals

- A second mode in the existing program, switched from the panel: Chords
  (what exists today) or Roughness.
- Roughness mode for 2, 3 and 4 voices, with one voice held at middle C and
  the others free over one octave above it:
  - 2 voices: the curve.
  - 3 voices: a surface over the two free voices, height and colour = roughness.
  - 4 voices: a block over the three free voices. Every grid sample smoother
    than a level is drawn as a dot; a Level slider grows the shells outward
    from the wells.
- Wells drawn as markers sized by depth. Clicking one plays it at its exact
  pitches and shows its intervals in semitones, the nearest simple ratios,
  its roughness and how far it is from the nearest piano chord.
- A list of wells ordered by roughness (the ladder), in the panel.
- The 12-note chords that fall inside the region stay visible as dots, so it
  is plain which sit in a well and which on a slope.
- A timbre choice that visibly moves the wells: at least harmonic,
  odd harmonics only, and stretched; with partial count and roll-off sliders.
- A scale strip: the chords typed in the existing progression box are
  stacked, the probe curve is drawn, its dips are marked, named and playable.

## Non-goals (this stage)

- 5 and 6 voices in Roughness mode (a 4D or 5D block needs its own answer).
- The folded view in Roughness mode. Roughness is unchanged by swapping
  voices, so only the low-to-high copy is drawn; octave folding does not
  apply because roughness changes with register.
- A proper field theory (dynamics, excitations). This stage is the scalar
  landscape only.
- Stage 2, below.

## Anti-goals

- Presenting roughness as a ranking of how good chords are. Raw roughness
  favours wide spacing and 7:4; the spike showed the major triad is a well
  but not the deepest. The panel says what the measure is.
- Snapping wells to piano notes or to named ratios. Wells are drawn where the
  field puts them; ratio names are labels with the offset shown.
- A scale picked by me. The scale strip marks every dip and shows its depth;
  any "these seven count" cut-off is a visible, adjustable threshold.

## Approaches

1. **A roughness mode in the existing viewer, field drawn as dots.** Reuses
   camera, sound, panel and voice switch. The field reads as a cloud, not a
   surface. **Chosen by the owner as stage 1.**
2. **A smooth volume drawn by a shader.** Looks most like a field; needs a
   custom render pass in Bevy. **Chosen by the owner as stage 2**, after
   stage 1 has been looked at. It gets its own short design then, because
   what stage 1 shows will decide what the volume must make readable.
3. **More static pictures first.** Cheapest, nothing to turn or hear.
   Not chosen. One throwaway picture was made and is the basis for this
   design.

## The measure

- Roughness of two pure tones: Sethares' fit to the Plomp-Levelt curve.
  For frequencies f1 <= f2 with amplitudes a1, a2:
  `s = 0.24 / (0.0207 * f1 + 18.96)`,
  `d = min(a1, a2) * (5 * exp(-3.51 * s * (f2 - f1)) - 5 * exp(-5.75 * s * (f2 - f1)))`.
  Roughness of a set of notes is the sum of `d` over every pair of partials,
  each pair once.
- Source: W. Sethares, `dissmeasure.m`, read 2026-11-29 at
  https://sethares.engr.wisc.edu/comprog.html. The page states no licence,
  so the published formula and constants are implemented afresh; no code is
  copied. The fuller explanation (consemi.html on the same site) was not read.
- Consequence used throughout: the roughness of a chord is the sum over its
  pairs of voices of a two-voice roughness, plus a constant for each voice's
  own partials. So any voice count is built from one two-voice table.
- Roughness depends on register, which is why one voice is pinned at middle C.

## Spike result (throwaway, 2026-11-29)

Harmonic timbre, 7 partials, amplitudes 0.88^k (constants then from memory:
0.021, 19, 3.5, 5.75 and no factor of 5; well positions do not depend on the
factor). Two-voice wells landed within 0.001 semitone of 7:6, 6:5, 5:4, 4:3,
7:5, 3:2, 5:3, 7:4 and 2:1. Three-voice wells sit where the trenches of the
three pairs cross; the 4:5:6 well is beside the C major dot, not on it. The
landscape has many shallow wells. The script and picture were not kept.

## Screen

```
+----------------------------------------------+-------------------+
|                                              | Mode  Chords|Rough |
|        .  . o .                              | Voices [4]        |
|     . o  .:::.  o .      o = well            | Timbre [harmonic] |
|       . .:::::. .        : = smoother than   | Partials 7  Roll  |
|     o  . ':::' .  o          the level       | Level   ---o----  |
|        .  . o .          # = piano chord     |-------------------|
|                                              | Well 3.86 7.02 9.69|
|                                              | ~ 5:4 3:2 7:4     |
|                                              | Ladder: 1 2 3 ... |
+----------------------------------------------+-------------------+
| scale strip   C    D    E  F    G    A   Bb  | Chords [C F G   ] |
|  _/\_/\__/\_/\_/\__/\_/\__/\_   dips marked  | Depth cut --o--   |
+--------------------------------------------------------------------+
```

## My calls (not owner decisions; say if any is wrong)

- The maths goes in `chord-math` as a new module with no dependencies,
  computed on the CPU. The pair-sum makes this fast enough; no compute
  shader in stage 1.
- Axes in Roughness mode are the free voices' intervals above the held
  voice, one axis each, so distances are how far those voices move.
- Free voices range over one octave above the held voice.
- Wells are found on the grid and then refined; wells that are only one
  voice doubling another at the unison or octave are listed but can be
  hidden with a checkbox, on by default.
- Stacked chords in the scale strip are placed in close position from
  middle C, and the probe sweeps the octave above middle C.
- In Roughness mode, sound uses the chosen timbre (same partials and
  roll-off as the field), so a well can be heard as well as seen. The
  existing fixed sound stays for Chords mode. Partials above 6 kHz are left
  out of the sound, as today.
- Roughness mode has its own points and state, separate from the Chords
  systems; it shares the camera, the panel, the audio queue and the
  screenshot flag. The 4D rotation and tumble controls are hidden in it:
  the block is already three-dimensional.
- The region is the low-to-high wedge: held voice lowest, free voices in
  rising order within the octave above. The 12-note chords shown are exactly
  those with lowest note middle C and the rest in rising order up to the C
  above.
- The scale strip measures the probe voice against the stacked chords only
  (no held C). All the chords' notes sound together as one set, a note
  shared by two chords counted once. The probe always sweeps middle C to the
  C above. The strip and all new controls are drawn with egui.
- "Depth" has two meanings, kept apart. In the block and on the surface,
  wells are ordered and sized by their roughness value alone (smoother =
  higher on the ladder, bigger marker). In the scale strip, a dip's depth is
  its drop below the lower of the two peaks beside it, and the cut slider
  uses that.
- Colour runs dark blue (smooth) to yellow (rough). My own pick.
- Default timbre: 7 harmonic partials, each 0.88 times the one below.

## Left to the builder

Grid step and point budget, how wells are refined, the exact stretched and
odd-harmonic presets, how the surface and strip are drawn, panel layout.

## Checks

- Unit checks, since other work will lean on this maths:
  - the pair formula reproduces values computed by hand from the constants;
  - two-voice wells for the default timbre fall within 0.02 semitone of
    3:2, 4:3, 5:4, 6:5 and 5:3;
  - a chord's roughness equals the sum over its voice pairs plus the
    per-voice constant, and is unchanged by swapping voices;
  - 4:5:6 is a local minimum for three voices;
  - the probe curve against a single note has the two-voice wells as dips.
- Then looking and listening: the picture is volatile look work. One
  screenshot per voice count through the existing `--screenshot` flag, and
  the owner trying it.
