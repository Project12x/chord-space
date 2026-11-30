//! Chords as points in a space with one axis per voice.
//!
//! `space` holds the geometry (folding, projection, voice leading) and
//! `theory` the music-facing layer (note names, chord symbols, chord types).
//! Nothing here depends on a renderer.

pub mod harmonicity;
pub mod roughness;
pub mod scale;
pub mod space;
pub mod theory;
