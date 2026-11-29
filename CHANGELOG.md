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
- `Cargo.lock` is committed although the machine's global ignore lists it:
  this is a program, and Bevy's API moves between versions.
