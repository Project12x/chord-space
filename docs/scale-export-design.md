# Scale export, comparison and the dip count: design

Date: 2026-11-30. Status: approved by the owner 2026-11-30 and built the
same day. Size: a small addition, so this is a short design.

## Changed while building and after review (2026-11-30)

The text below is as approved. These are the departures:

- **The saved file always ends at 1200 cents**, not at a stretched
  timbre's own octave: the strip only looks from 0 to 1200, so a file
  ending anywhere else would cover a range that was never searched. A
  comment in the file gives the timbre's own octave when it differs.
- **Saved files go to `scales/` in the folder the program is run from.**
- **The built-in list** has no separate minor pentatonic or modes: every
  note of a named scale is tried as the start, so a scale and its modes are
  one entry, and major and minor are not told apart. It also has 5 equal
  steps, the Pythagorean chromatic, whole tone, and the 12-equal diatonic
  and pentatonic.
- **A match says how many of the found notes were already sounding.** Those
  are dips by construction, so a match made of them says only what the
  chords spell. An independent review pointed out that the first version
  gave no such warning.
- **The two ends of the octave count as one note** in the dip count; the
  first version counted both.
- **The dip count covers the first 8 chords** in the viewer.
- The default depth cut on the command line is 0.15, as in the viewer.

## What the count showed

`outputs/dip-count/table.md`, from `tools/dip_count.py`.

- **The stated prediction did not hold.** The number of marked dips rises
  or holds as chords are stacked, in every progression and at every blend
  tried. Example, C F G at blend 0: 4, 5, 7.
- **Most of that rise is the weakness named below.** Each new sounding
  note is a dip by construction. At blend 0 nearly every marked dip is a
  sounding note (7 of 7 for C F G), so with roughness alone the found scale
  is the chords' own notes.
- **Looked at afterwards, not predicted:** the dips that are *not* on
  sounding notes, which are the places still open to a new voice, fall as
  chords from one key are stacked (C F G at blend 0.5: 4, 4, 2; C Dm Em F G
  Am: 4, 2, 3, 2, 2, 2) and do not fall when the chords come from distant
  keys (C F#: 4, 6; C Ebm F#: 4, 6, 5). This split was in the table by
  design but was not the stated test, so it is a lead, not a result.

## Intent

The scale strip finds a scale: the dips of the cost curve when one more
voice sweeps the octave over the stacked chords. Today that scale can only
be looked at. This makes it something that can be saved, compared with
scales that have names, and counted.

The count is for the owner's statement: "as more connections resonate at
more positions along the number line there are fewer options for
sampling." In the strip that reads as: the more notes are sounding, the
fewer deep dips are left for a new voice.

## What gets built

1. **Save the scale.** A "Save scale" button in the strip window, and
   `chord-score dips --scl <file>`. Both write the marked dips as a Scala
   `.scl` file: pitches in cents above the held note, comment lines saying
   the chords, timbre, blend and depth cut that produced it.
2. **Compare with named scales.** The strip window and `chord-score
   compare` list the closest named scales: how many of the found notes
   have a partner within a tolerance, how many of the named scale's notes
   were found, and the average miss in cents.
   - A small built-in list worked out from ratios and equal divisions:
     12, 19 and 7 equal steps; Pythagorean and just diatonic major; just
     minor; the major and minor pentatonics; the harmonic series 8 to 16.
   - Any folder of `.scl` files the owner points it at (`--scales <folder>`),
     so the full Scala archive can be used once downloaded.
3. **Count the dips as chords are stacked.** For a progression of k
   chords, the strip is computed for the first chord, the first two, and
   so on. A small table in the strip window, and `chord-score dips
   --growing`, give the number of marked dips at each stage.

## The count, stated before looking

- The owner's statement predicts the number of marked dips falls, or at
  least does not rise, as chords are added.
- Two counts are given, because "marked" depends on the cut: dips at least
  a fixed share of the deepest dip of that stage (the strip's present
  rule), and dips deeper than a fixed amount in the measure's own units,
  the same amount at every stage. They can disagree; both are shown.
- Shown for at least C, C F, C F G and for a progression with no shared
  tones, at blend 0 and 0.5, with the default timbre. Whatever comes out
  is reported.
- Known weakness: stacked notes are themselves dips (matching overtones
  stop beating), so adding notes adds a few dips by construction. The
  table says how many dips sit on notes already sounding.

## Approaches to "known scales"

1. **A small built-in list plus any folder of `.scl` files. Chosen (my
   pick).** Nothing to licence, and the big archive still works.
2. Ship the Scala archive (over 5,350 scales). Its pages say it "can be
   freely downloaded" but state no licence or redistribution terms (read
   2026-11-30), so it cannot go in a public repo.
3. Export only, and compare by hand in other software. Leaves the
   comparison, which is the interesting part, undone.

## Format facts used

Read 2026-11-30 from huygens-fokker.org/scala/scl_format.html: lines
starting with `!` are comments; the first other line is the description,
the next the number of pitches; one pitch per line; a value with a period
is cents, otherwise a ratio; 1/1 is implicit and not listed; anything
after the value is ignored; negative ratios are an error. The page does
not require the last line to be the octave, though its example ends on
2/1.

## Non-goals

- Tunings other than 12 equal steps for the chords themselves; MIDI or
  retuning output; a tuning (`.kbm`) keyboard map.
- New measures and the cooling population, later on the list.

## My calls (say if any is wrong)

- The file ends with the octave (`2/1`), added if no marked dip sits
  there, with a comment saying it was added. With the stretched timbre
  the stretched octave is written in cents instead.
- Saved files go to a `scales/` folder beside where the program runs,
  named from the chords and the blend; an existing file is never
  overwritten (a number is added).
- Comparison ignores which note the scale starts on: every rotation of the
  named scale is tried and the best is reported, with the rotation named.
  Tolerance 15 cents, shown.
- Reading `.scl` files is defensive: size caps, bad lines give a named
  error for that file and the rest of the folder is still read.

## Checks

- Tested: a written file reads back to the same pitches; the format rules
  above (comments, cents against ratios, trailing text, a bare integer as
  a ratio, negative ratio refused); 12 equal steps compared with itself
  is a perfect match at every rotation; just major against 12 equal steps
  gives the known misses (the third 13.7 cents flat); a damaged file does
  not stop a folder being read.
- Then the dip-count table is produced once and shown to the owner with
  screenshots of the strip window.
