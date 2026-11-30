//! Harmonicity: how strongly a chord's overtones, taken together, point at
//! one fundamental.
//!
//! This is the harmonicity model of P. M. C. Harrison and M. T. Pearce
//! ("An energy-based generative sequence model for testing sensory theories
//! of Western harmony", ISMIR 2018), built on A. J. Milne's spectral model
//! of pitch classes. The steps and defaults were read on 2026-11-29 from
//! the authors' R packages `har18` and `hrep` (github.com/pmcharrison, MIT
//! licence, copyright 2018 Peter M. C. Harrison) and implemented afresh:
//!
//! 1. Each note becomes overtones on the circle of pitch classes, so
//!    octaves are identical. Each overtone is blurred by a Gaussian.
//! 2. A template, one note treated the same way, is slid round the circle.
//!    At each position the cosine similarity between chord and template is
//!    taken, giving the chord's "virtual pitch" profile.
//! 3. Harmonicity is how peaked that profile is: its Kullback-Leibler
//!    divergence from a flat profile, in bits.
//!
//! The published code works on a 1200-bin array. Here the blurred spectra
//! are compared in closed form (two Gaussians overlap as one wider
//! Gaussian), so a chord can be scored between grid points. The published
//! values are reproduced to about three decimal places; see the tests.
//!
//! Unlike roughness this scores the chord as a whole, not as a sum over
//! pairs, and it ignores register.

use crate::roughness::{self, Field, SPAN, Timbre, Well, mixed_cost};

/// Standard deviation of the blur applied to every overtone, in cents.
pub const BLUR_CENTS: f64 = 6.83;
/// Positions of the template round the circle in the published model.
pub const POSITIONS: usize = 1200;
/// Positions used when filling a whole field: enough to resolve the blur,
/// at a third of the cost.
pub const FIELD_POSITIONS: usize = 400;
const CIRCLE: f64 = 1200.0;
/// Entries per cent in the overlap table.
const TABLE_PER_CENT: f64 = 4.0;

/// The timbre the model was published with: 12 overtones, the i-th weighted
/// `1 / i^0.75`.
pub fn published_timbre() -> Timbre {
    Timbre {
        ratios: (1..=12).map(|i| i as f64).collect(),
        amps: (1..=12).map(|i| (i as f64).powf(-0.75)).collect(),
    }
}

/// The model for one timbre.
#[derive(Debug, Clone)]
pub struct Harmonicity {
    /// Overlap of one note's blurred spectrum with a copy of itself shifted
    /// round the circle, tabulated every quarter cent.
    overlap: Vec<f64>,
}

impl Harmonicity {
    /// The model with every overtone at its exact place on the circle.
    pub fn new(t: &Timbre) -> Self {
        Self::build(t, false)
    }

    /// The model exactly as published: each overtone is moved to the nearest
    /// whole cent, because the published code works on a 1200-bin array.
    /// Used to check this implementation against the published values.
    pub fn as_published(t: &Timbre) -> Self {
        Self::build(t, true)
    }

    fn build(t: &Timbre, whole_cents: bool) -> Self {
        let blur_cents = BLUR_CENTS;
        // Where each overtone falls on the circle, in cents.
        let places: Vec<f64> = t
            .ratios
            .iter()
            .map(|r| {
                let cents = CIRCLE * r.max(1e-9).log2();
                (if whole_cents { cents.round() } else { cents }).rem_euclid(CIRCLE)
            })
            .collect();
        // Two Gaussians of spread s overlap as one of spread s * sqrt(2).
        let spread = blur_cents * std::f64::consts::SQRT_2;
        let scale = 1.0 / (spread * (2.0 * std::f64::consts::PI).sqrt());
        let entries = (CIRCLE * TABLE_PER_CENT) as usize;
        let mut overlap = vec![0.0; entries];
        for (k, slot) in overlap.iter_mut().enumerate() {
            let shift = k as f64 / TABLE_PER_CENT;
            let mut total = 0.0;
            for (pa, wa) in places.iter().zip(&t.amps) {
                for (pb, wb) in places.iter().zip(&t.amps) {
                    // Shortest way round the circle between the two overtones.
                    let mut gap = (shift + pa - pb).rem_euclid(CIRCLE);
                    if gap > CIRCLE / 2.0 {
                        gap -= CIRCLE;
                    }
                    let z = gap / spread;
                    if z.abs() < 9.0 {
                        total += wa * wb * scale * (-0.5 * z * z).exp();
                    }
                }
            }
            *slot = total;
        }
        Self { overlap }
    }

    /// Overlap at a shift in cents, between table entries.
    fn overlap_at(&self, cents: f64) -> f64 {
        let entries = self.overlap.len();
        let x = cents.rem_euclid(CIRCLE) * TABLE_PER_CENT;
        let low = x.floor();
        let i = low as usize % entries;
        let j = (i + 1) % entries;
        let f = x - low;
        self.overlap[i] * (1.0 - f) + self.overlap[j] * f
    }

    /// One note's contribution to the profile at every template position.
    fn profile_of(&self, semis: f64, positions: usize) -> Vec<f64> {
        let note = semis * 100.0;
        (0..positions)
            .map(|k| self.overlap_at(k as f64 * CIRCLE / positions as f64 - note))
            .collect()
    }

    /// Harmonicity of a chord, in bits. `semis` are all its voices in
    /// semitones; only pitch class matters. `positions` is how many places
    /// round the circle the template is tried at (`POSITIONS` as published).
    pub fn value(&self, semis: &[f64], positions: usize) -> f64 {
        let positions = positions.max(2);
        let mut profile = vec![0.0; positions];
        for s in semis {
            for (slot, v) in profile.iter_mut().zip(self.profile_of(*s, positions)) {
                *slot += v;
            }
        }
        peakedness(&profile)
    }

    /// Harmonicity on the same grid as `roughness::field`: `n` voices (2 to
    /// 4), one held at 0, the others low to high within the octave above.
    pub fn field(&self, n: usize, step: f64) -> Field {
        let (size, step) = Field::grid(step);
        let profiles: Vec<Vec<f64>> =
            (0..size).map(|i| self.profile_of(i as f64 * step, FIELD_POSITIONS)).collect();
        let mut profile = vec![0.0; FIELD_POSITIONS];
        Field::from_fn(n, step, |at| {
            profile.copy_from_slice(&profiles[0]);
            for &a in at {
                for (slot, v) in profile.iter_mut().zip(&profiles[a]) {
                    *slot += v;
                }
            }
            peakedness(&profile)
        })
    }

    /// The value used by `field` at any point, so wells can be refined
    /// between grid points on the same footing as the grid.
    pub fn field_value(&self, free_semis: &[f64]) -> f64 {
        let mut all = vec![0.0];
        all.extend_from_slice(free_semis);
        self.value(&all, FIELD_POSITIONS)
    }

    /// Harmonicity of `notes` plus one more voice as it sweeps the octave
    /// above the held pitch: `steps + 1` points of (pitch, harmonicity).
    pub fn probe(&self, notes: &[f64], steps: usize) -> Vec<(f64, f64)> {
        if notes.is_empty() {
            return Vec::new();
        }
        let steps = steps.max(1);
        let mut base = vec![0.0; FIELD_POSITIONS];
        for note in notes {
            for (slot, v) in base.iter_mut().zip(self.profile_of(*note, FIELD_POSITIONS)) {
                *slot += v;
            }
        }
        let mut profile = vec![0.0; FIELD_POSITIONS];
        (0..=steps)
            .map(|k| {
                let semis = SPAN * k as f64 / steps as f64;
                profile.copy_from_slice(&base);
                for (slot, v) in profile.iter_mut().zip(self.profile_of(semis, FIELD_POSITIONS)) {
                    *slot += v;
                }
                (semis, peakedness(&profile))
            })
            .collect()
    }
}

/// Kullback-Leibler divergence, in bits, of a profile (scaled to sum to 1)
/// from a flat one. The cosine similarity's two lengths are the same at
/// every position, so they cancel in the scaling and are never computed.
fn peakedness(profile: &[f64]) -> f64 {
    let total: f64 = profile.iter().sum();
    if !(total > 0.0) || !total.is_finite() {
        return 0.0;
    }
    let n = profile.len() as f64;
    profile
        .iter()
        .filter(|v| **v > 0.0)
        .map(|v| {
            let p = v / total;
            p * (p * n).log2()
        })
        .sum()
}

/// The mixed field and its wells: `blend` 0 is roughness alone, 1 is
/// harmonicity alone. Both fields must come from the same timbre, voice
/// count and step. The `refine_limit` lowest wells are slid between grid
/// points; the cost used there has unclamped shares, because a clamped
/// share is flat below the lowest grid value and a well there would never
/// leave the grid.
pub fn mixed_wells(
    t: &Timbre,
    rough: &Field,
    harmonic: &Field,
    model: &Harmonicity,
    blend: f32,
    refine_limit: usize,
) -> (Field, Vec<Well>) {
    let field = Field::mix(rough, harmonic, blend);
    let w = blend as f64;
    let wells = roughness::wells_with(&field, refine_limit, |semis| {
        let all: Vec<f64> = std::iter::once(0.0).chain(semis.iter().copied()).collect();
        let r = rough.share(roughness::chord(t, &all));
        let h = harmonic.share(model.field_value(semis));
        (1.0 - w) * r + w * (1.0 - h)
    });
    (field, wells)
}

/// Rescale each curve to its own range and mix them as the fields are
/// mixed. With no harmonicity curve the roughness share is returned.
pub fn mix_curves(rough: &[(f64, f64)], harmonic: &[(f64, f64)], blend: f32) -> Vec<(f64, f64)> {
    let share = |curve: &[(f64, f64)]| -> Vec<f32> {
        let low = curve.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let high = curve.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        let range = high - low;
        curve
            .iter()
            .map(|p| if range > 1e-12 { ((p.1 - low) / range) as f32 } else { 0.0 })
            .collect()
    };
    let rough_share = share(rough);
    let harm_share = share(harmonic);
    rough
        .iter()
        .enumerate()
        .map(|(i, (semis, _))| {
            let cost = match harm_share.get(i) {
                Some(h) => mixed_cost(rough_share[i], *h, blend),
                None => rough_share[i],
            };
            (*semis, cost as f64)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roughness::{self, mixed_cost};

    fn published() -> Harmonicity {
        Harmonicity::new(&published_timbre())
    }

    #[test]
    fn reproduces_the_published_values() {
        // README of the har18 package: pitch classes 0 4 7 and 0 3 6.
        let h = Harmonicity::as_published(&published_timbre());
        let major = h.value(&[0.0, 4.0, 7.0], POSITIONS);
        let diminished = h.value(&[0.0, 3.0, 6.0], POSITIONS);
        assert!((major - 0.9373149).abs() < 2e-5, "major triad gives {major}");
        assert!((diminished - 0.7225033).abs() < 2e-5, "diminished triad gives {diminished}");
        // With overtones at their exact places the values shift slightly
        // (0.9415 and 0.7252); that version is what the viewer uses.
        let exact = published();
        assert!((exact.value(&[0.0, 4.0, 7.0], POSITIONS) - 0.94148).abs() < 1e-3);
        assert!((exact.value(&[0.0, 3.0, 6.0], POSITIONS) - 0.72519).abs() < 1e-3);
    }

    #[test]
    fn ignores_voice_order_and_register() {
        let h = published();
        let base = h.value(&[0.0, 3.86, 7.02], POSITIONS);
        assert!((h.value(&[7.02, 0.0, 3.86], POSITIONS) - base).abs() < 1e-9);
        assert!((h.value(&[0.0, 15.86, 7.02], POSITIONS) - base).abs() < 1e-9);
        assert!((h.value(&[-12.0, 3.86, 19.02], POSITIONS) - base).abs() < 1e-9);
    }

    #[test]
    fn a_harmonic_series_chord_beats_an_even_one() {
        let h = published();
        let just = h.value(&[0.0, 3.8631, 7.0196], POSITIONS);
        let piano = h.value(&[0.0, 4.0, 7.0], POSITIONS);
        let augmented = h.value(&[0.0, 4.0, 8.0], POSITIONS);
        assert!(just > piano, "{just} vs {piano}");
        assert!(piano > augmented, "{piano} vs {augmented}");
        // One note alone is the most harmonic thing there is.
        assert!(h.value(&[0.0], POSITIONS) > just);
    }

    #[test]
    fn one_overtone_stays_finite() {
        let h = Harmonicity::new(&Timbre::harmonic(1, 0.88));
        let v = h.value(&[0.0, 4.0, 7.0], POSITIONS);
        assert!(v.is_finite() && v > 0.0);
        let f = h.field(3, 0.5);
        assert!(f.min.is_finite() && f.max >= f.min);
        assert!(h.probe(&[], 10).is_empty());
        assert_eq!(peakedness(&[0.0, 0.0]), 0.0);
    }

    #[test]
    fn field_matches_the_point_value() {
        let h = Harmonicity::new(&Timbre::harmonic(7, 0.88));
        let f = h.field(4, 0.5);
        assert_eq!(f.samples.len(), 2925);
        for sample in f.samples.iter().step_by(131) {
            let semis: Vec<f64> = sample.at.iter().map(|a| *a as f64 * f.step).collect();
            let exact = h.field_value(&semis);
            assert!((sample.value as f64 - exact).abs() < 1e-5, "{semis:?}");
        }
        let curve = h.probe(&[0.0, 4.0, 7.0], 24);
        assert_eq!(curve.len(), 25);
        assert!((curve[4].1 - h.value(&[0.0, 4.0, 7.0, 2.0], FIELD_POSITIONS)).abs() < 1e-9);
    }

    #[test]
    fn mixing_keeps_the_two_ends_exact() {
        let t = Timbre::harmonic(7, 0.88);
        let rough = roughness::field(&t, 3, 0.5);
        let harmonic = Harmonicity::new(&t).field(3, 0.5);
        let only_rough = Field::mix(&rough, &harmonic, 0.0);
        let only_harmonic = Field::mix(&rough, &harmonic, 1.0);
        for ((r, h), (a, b)) in rough
            .samples
            .iter()
            .zip(&harmonic.samples)
            .zip(only_rough.samples.iter().zip(&only_harmonic.samples))
        {
            assert!((a.value - rough.normalised(r.value as f64)).abs() < 1e-6);
            assert!((b.value - (1.0 - harmonic.normalised(h.value as f64))).abs() < 1e-6);
        }
        assert_eq!(mixed_cost(0.2, 0.9, 0.5), 0.5 * 0.2 + 0.5 * (1.0 - 0.9));
        // A flat field (zero range) mixes without NaN.
        let flat = Field::from_fn(3, 0.5, |_| 1.0);
        assert!(Field::mix(&flat, &flat, 0.5).samples.iter().all(|s| s.value.is_finite()));
    }

    #[test]
    fn mixed_wells_follow_the_blend() {
        let t = Timbre::harmonic(7, 0.88);
        let rough = roughness::field(&t, 2, 0.05);
        let model = Harmonicity::new(&t);
        let harmonic = model.field(2, 0.05);
        // At 0 they are the roughness wells.
        let plain = roughness::wells(&t, &rough);
        let (_, at_zero) = mixed_wells(&t, &rough, &harmonic, &model, 0.0, usize::MAX);
        assert_eq!(plain.len(), at_zero.len());
        for (a, b) in plain.iter().zip(&at_zero) {
            assert!((a.semis[0] - b.semis[0]).abs() < 0.002);
        }
        // At 1 the deepest well that is not a doubling is the fifth or the
        // fourth: they are the same pair of pitch classes, so harmonicity
        // scores them alike.
        let (_, at_one) = mixed_wells(&t, &rough, &harmonic, &model, 1.0, usize::MAX);
        let best = at_one.iter().find(|w| !w.doubling).unwrap().semis[0];
        assert!((best - 7.02).abs() < 0.05 || (best - 4.98).abs() < 0.05, "best at {best}");
    }

    #[test]
    fn unrefined_wells_stay_on_the_grid() {
        let t = Timbre::harmonic(7, 0.88);
        let rough = roughness::field(&t, 2, 0.05);
        let exact = |s: &[f64]| roughness::chord(&t, &[0.0, s[0]]);
        let all = roughness::wells_with(&rough, usize::MAX, exact);
        let few = roughness::wells_with(&rough, 2, exact);
        // The same wells are found; only the lowest two are slid off the grid.
        assert_eq!(all.len(), few.len());
        let on_grid = |x: f64| ((x / rough.step).round() * rough.step - x).abs() < 1e-9;
        assert!(few.iter().filter(|w| !on_grid(w.semis[0])).count() <= 2);
        assert!(few.windows(2).all(|w| w[0].value <= w[1].value));
    }

    #[test]
    fn mixed_wells_at_zero_are_the_roughness_wells() {
        let t = Timbre::harmonic(7, 0.88);
        let rough = roughness::field(&t, 2, 0.05);
        let harmonic = Harmonicity::new(&t).field(2, 0.05);
        let mixed = Field::mix(&rough, &harmonic, 0.0);
        let plain = roughness::wells(&t, &rough);
        let from_mix = roughness::wells_with(&mixed, usize::MAX, |s| {
            rough.normalised(roughness::chord(&t, &[0.0, s[0]])) as f64
        });
        assert_eq!(plain.len(), from_mix.len());
        for well in &plain {
            assert!(
                from_mix.iter().any(|w| (w.semis[0] - well.semis[0]).abs() < 0.002),
                "roughness well at {} missing from the mix",
                well.semis[0]
            );
        }
    }
}
