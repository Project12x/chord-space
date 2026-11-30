# Command-line scorer and the Exp 5 harmonicity check: design

Date: 2026-11-30. Status: approved by the owner 2026-11-30 and built the
same day. Size: a small addition, so this is a short design.

## Corrections made after the first run (2026-11-30)

The text below is as approved. An independent review of the first run found
faults in it, and the check was corrected and run again. What changed:

- **The junction definition was misquoted.** Exp 5 counts a block with
  exactly three notes, not "three or more". Pooling threes and fours also
  broke the comparison: settled grids' blocks are mostly threes, shuffled
  grids' mostly fours, and sets of three score higher than sets of four
  whatever they are. The verdict is now on three-note blocks alone, with
  four-note blocks beside them.
- **"Distinct notes" could not use Exp 5's rounded note classes.** Only 46
  of the 288 grids settled into 12 notes, and none of the stretched ones.
  Two cells are the same note when their pitches, octaves set aside, are
  within half a semitone.
- **The stretched arm** has its blocks chosen once, on its own stretched
  octave, and the same blocks are scored both ways. "Its own stretched
  template" is done by dividing the pitches by the stretch, which turns the
  arm's overtones into a harmonic series.
- **What a positive result can show is narrower than stated.** Every pair
  of cells in a 2 x 2 block is a pair of neighbours with its own pair cost,
  so harmonic junctions are what a pair cost would give. Settled above
  shuffled says a pair cost is enough to produce harmonic sets. It cannot
  say whether anything collective is at work beyond the pairs.
- **45 arm-and-temperature cells are tested**, so one or two would pass the
  7-of-8 rule by chance. The pattern across cells is what counts.
- The whole-grid score is written for grids that found a division only, and
  has no control, so nothing is read from it.
- Repeated tone sets are not scored once and reused; it was not needed.
- The scorer's settings are on the first output line, not on every line.

## Intent

`chord-math` holds the roughness and harmonicity maths, but only the viewer
can call it. The owner's experiments (`D:/Code/Theory-Workbench/experiments/mft-suite`)
are Python. A small command-line program lets them use the same maths.

Its first use is the check proposed on 2026-11-29: the owner's results
needed only a pair cost plus temperature to produce scales, and
harmonicity was never put in. Does harmonicity come out of cooling anyway?

## What gets built

1. **`chord-score`**, a third crate in this workspace: a command-line
   program on top of `chord-math`.
   - Reads tone sets as JSON lines on standard input (or a file): pitches
     in semitones, cents, octaves or hertz, with a reference pitch.
   - Writes one JSON line per set: roughness, harmonicity, and the timbre
     and settings used, so a result carries what made it.
   - Timbre flags as in the viewer (`--timbre`, `--partials`), plus
     explicit amplitudes, so a caller can match its own experiment.
   - A second command lists the wells of a field and the dips of a scale
     strip as JSON (the numbers the viewer shows).
2. **`tools/exp5_harmonicity.py`**, in this repo: reads the saved Exp 5
   grids, read-only, sends tone sets to `chord-score`, and writes a table
   and one figure under `outputs/` here.

## The check, stated before running

Data: `artifacts/exp5/grids.npz`, 4 arms x 9 temperatures x 8 starts, each
a 100 x 100 grid of pitches. Nothing is re-run.

Scored with Exp 5's own six overtone amplitudes. For each grid:

- **Junctions.** Every 2 x 2 block holding three or more distinct notes
  (Exp 5's own junction definition), scored at its actual pitches. Control:
  the same grid shuffled, as Exp 5 does for its triad share.
- **Whole grid.** The harmonicity of the grid's notes taken together, as a
  set.

Readings fixed in advance:

- Settled junctions score clearly above shuffled ones, and more so as the
  temperature falls, in both the hearing arm and the physical arm:
  harmonicity is coming out of the pair cost alone. It needs no separate
  home in the framework.
- No difference from shuffled: nothing collective appears from the pair
  cost here. That does not show harmonicity is missing from the physics,
  only that this model does not produce it.
- The stretched arm is scored twice, with a harmonic template and with its
  own stretched one. If harmonicity is emergent it should show only with
  the matching template.

"Clearly above" means the settled mean exceeds the shuffled mean in at
least 7 of the 8 starts at that temperature.

## Limits to say out loud

- Exp 5's own verdicts are `CALIBRATION_PARTIAL` (hearing arm) and
  `INCONCLUSIVE` (physical arm). This check inherits that: it can only be
  as strong as those grids.
- Harmonicity scores a chord and its mirror image alike, so it cannot tell
  major from minor.
- Both measures are hearing models. The check says whether one hearing
  model's quantity appears in the settled states, nothing more.

## Approaches

1. **A command-line program with JSON in and out. Chosen (my pick).** Works
   from any language, nothing to install on the Python side, and the tool
   name and settings travel with each result.
2. A Python extension module built from the Rust code. Faster per call, but
   adds a build toolchain to the experiment suite for one consumer.
3. Re-implement harmonicity in Python inside mft-suite. Two copies of the
   maths that can drift apart.

## Non-goals

- Changing anything in Theory-Workbench. Another session is working there
  today (Exp 10 to 14). If the owner wants this check in the suite as a
  preregistered experiment, that is a separate step.
- New measures, scale export, the cooling population. Those are later
  items on the list.

## My calls (say if any is wrong)

- JSON reading and writing uses `serde` and `serde_json` (MIT or Apache-2.0),
  the first outside dependencies of the maths side. `chord-math` itself
  stays dependency-free.
- The analysis script lives here, not in mft-suite, for the reason above.
- Repeated tone sets are scored once and reused.

## Checks

- Tested: the scorer's numbers equal `chord-math`'s for the two published
  harmonicity values and one hand roughness value; each unit of pitch gives
  the same result for the same chord; bad input gives an error line, not a
  crash.
- Then the check itself is run once and the table shown to the owner,
  whichever way it comes out.
