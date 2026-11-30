# Harmonicity and the blend: design

Date: 2026-11-29. Status: approved by the owner 2026-11-29 and built the same day.

Found while building: the published code moves each overtone to the nearest
whole cent. Doing the same reproduces the published values to five decimal
places; with exact overtone places, which the viewer uses, they shift by
about 0.004 (0.9415 and 0.7252). Changed while building (my calls): only
the 240 lowest wells are slid to their exact place, the rest stay on the
grid; fields are sampled at 400 template positions, not 1200. Size: a medium addition
to Roughness mode, so this is a short design.

## Intent

Roughness alone behaves like a repulsion: it keeps voices from crowding and
favours wide spacing, and it leaves many shallow wells. The owner is using
the viewer to picture his "consonant universe" physics, where "dissonance
absolutely is a physical cost - and consonance is a sign of a low energy
minima". A second, attracting ingredient is missing from the picture.
Asked how to add one, the owner chose "2": a second measure plus a blend.

## What it adds

- **Harmonicity** as a second field over the same region: how strongly a
  chord's overtones, taken together, point at one fundamental.
- **A blend** of the two on one slider, so the wells can be watched moving
  as the pull toward one fundamental is turned up.

## The measure

Harrison and Pearce's harmonicity model, built on Milne's spectral model.
Read 2026-11-29 from the code of the R packages `har18` and `hrep`
(github.com/pmcharrison, both MIT, copyright 2018 Peter M. C. Harrison);
the papers themselves were not read.

1. Each note becomes overtones on a circle of pitch classes (octaves are
   identical): overtone i sits `1200 * log2(i)` cents above the note with
   weight `1 / i^0.75`, 12 overtones counting the fundamental.
2. Each overtone is blurred by a Gaussian of standard deviation 6.83 cents.
   Overtones that coincide add.
3. A template, one note treated the same way, is slid round the circle. At
   each of 1200 positions the cosine similarity between chord and template
   is taken. That is the chord's "virtual pitch" profile.
4. Harmonicity is how peaked that profile is: its Kullback-Leibler
   divergence from a flat profile, in bits.

Published check values: the piano major triad gives 0.9373149 and the piano
diminished triad 0.7225033.

Consequences: it scores the chord as a whole, not as a sum over pairs; it
ignores register, where roughness depends on it; it is continuous, so it
makes a landscape.

## Approaches

1. A switch between roughness and harmonicity. A published model shown as
   it is; nothing shows the two acting together.
2. **The switch plus a blend. Chosen by the owner.** The blend is the part
   that pictures a repulsion and an attraction together.
3. A ratio score (such as Tenney height) as a column in the lists. Exists
   only at exact ratios, so no landscape. Not chosen.

## Goals

- One control, **Measure**, a slider from roughness (0) to harmonicity (1)
  with buttons for the two ends and the middle. The ends are the two
  measures alone: Sethares' roughness formula, and Harrison and Pearce's
  harmonicity method applied to the chosen timbre (their published spectrum
  is used only for the check values). Everything in Roughness mode follows it: the
  curve, surface and cloud, the wells, the named-chord rings, and the scale
  strip.
- The named-chord list and the selection read-out show both numbers
  whatever the slider says.
- The timbre controls drive both measures.

## Non-goals

- A familiarity or learned term, temperature, or any other model from the
  owner's table. Cooling a population on this landscape is a separate
  piece of work, as is the shader volume.
- Changing Chords mode.

## Anti-goals

- Presenting the blend as a published model or as physics. The panel says
  the two ends are published hearing models and the mix between them is
  this program's own.
- Hiding the scale choice. The two measures have different units, so each
  is rescaled to its own range over the region before mixing; a different
  rescaling would move the blended wells. The panel says so.

## My calls (not owner decisions; say if any is wrong)

- Low is good everywhere, so harmonicity is drawn upside down: the cost is
  one minus harmonicity's share of its range. Blend cost = (1 - w) x
  roughness share + w x (1 - harmonicity share).
- Harmonicity uses the viewer's chosen timbre for both chord and template,
  so the timbre controls mean one thing. The published defaults (12
  overtones, weights 1/i^0.75) are used only to check the code against the
  published values.
- The blur (6.83 cents) stays fixed and is not a control.
- The scale strip follows the slider: the extra voice is scored together
  with the stacked chords, each measure rescaled over the strip's own range.
- The mode keeps its name, Roughness, with Measure inside it.
- The model is implemented afresh in `chord-math` from the published code's
  logic, with credit in the source and README. Its blurred spectra are
  computed in closed form instead of on a 1200-bin array, so values can be
  taken between grid points; agreement with the published numbers is
  checked to 0.005.

## Left to the builder

How the fields are stored and mixed, grid steps (harmonicity peaks are
narrow; the 4-voice grid may need to be finer or the wells refined harder),
how wells are found on a mixed field, panel layout.

## Checks

- Maths, tested: the two published values are reproduced with the published
  defaults; harmonicity is unchanged by swapping voices and by moving a
  voice an octave; 4:5:6 scores higher than the piano augmented triad; the
  slider at 0 gives exactly the present roughness field and wells; at 1 the
  wells are the harmonicity peaks.
- Then looking: screenshots at slider 0, 0.5 and 1 for 3 and 4 voices, and
  the owner trying it. Look work is volatile; no snapshot tests.
