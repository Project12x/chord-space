//! Roughness as a scalar field over voice space.
//!
//! Two tones close in pitch beat against each other. Summing that over every
//! pair of overtones gives one number for any set of notes: a landscape whose
//! valleys ("wells") are where the overtones line up.
//!
//! The measure is Sethares' fit to the Plomp-Levelt curve (W. Sethares,
//! `dissmeasure.m`, read 2026-11-29 at
//! <https://sethares.engr.wisc.edu/comprog.html>). The formula and constants
//! are implemented afresh; no code is copied. It measures beating, not how
//! good a chord is: it favours wide spacing.
//!
//! Roughness depends on register, so one voice is held at middle C and every
//! pitch here is given in semitones above it.

/// MIDI number of the held voice.
pub const HELD_MIDI: f64 = 60.0;
const HELD_HZ: f64 = 261.625_565_3;
/// The free voices range over this many semitones above the held voice.
pub const SPAN: f64 = 12.0;

/// Frequency of a pitch given in semitones above the held voice.
pub fn hz(semis_above_held: f64) -> f64 {
    HELD_HZ * 2f64.powf(semis_above_held / 12.0)
}

/// The overtones of one voice: frequency ratios to the fundamental and their
/// amplitudes.
#[derive(Debug, Clone, PartialEq)]
pub struct Timbre {
    pub ratios: Vec<f64>,
    pub amps: Vec<f64>,
}

impl Timbre {
    fn from_ratios(ratios: Vec<f64>, rolloff: f64) -> Self {
        let amps = (0..ratios.len()).map(|k| rolloff.powi(k as i32)).collect();
        Self { ratios, amps }
    }

    /// Overtones at 1, 2, 3... times the fundamental.
    pub fn harmonic(partials: usize, rolloff: f64) -> Self {
        Self::from_ratios((1..=partials.max(1)).map(|k| k as f64).collect(), rolloff)
    }

    /// Odd overtones only (1, 3, 5...), as in a closed pipe.
    pub fn odd(partials: usize, rolloff: f64) -> Self {
        Self::from_ratios((0..partials.max(1)).map(|k| (2 * k + 1) as f64).collect(), rolloff)
    }

    /// Harmonic overtones with the octave stretched or squeezed: overtone k
    /// sits at `octave^log2(k)`, so 2.0 is the plain harmonic series.
    pub fn stretched(partials: usize, rolloff: f64, octave: f64) -> Self {
        let ratios = (1..=partials.max(1)).map(|k| octave.powf((k as f64).log2())).collect();
        Self::from_ratios(ratios, rolloff)
    }
}

/// Roughness of two pure tones. The order of the tones does not matter.
pub fn pair(f1: f64, a1: f64, f2: f64, a2: f64) -> f64 {
    let low = f1.min(f2);
    let difference = (f2 - f1).abs();
    let s = 0.24 / (0.0207 * low + 18.96);
    a1.min(a2) * (5.0 * (-3.51 * s * difference).exp() - 5.0 * (-5.75 * s * difference).exp())
}

/// Roughness between two voices: every overtone of one against every
/// overtone of the other.
pub fn between(t: &Timbre, hz_a: f64, hz_b: f64) -> f64 {
    let mut total = 0.0;
    for (ra, aa) in t.ratios.iter().zip(&t.amps) {
        for (rb, ab) in t.ratios.iter().zip(&t.amps) {
            total += pair(hz_a * ra, *aa, hz_b * rb, *ab);
        }
    }
    total
}

/// Roughness inside one voice: its own overtones against each other.
pub fn within(t: &Timbre, hz: f64) -> f64 {
    let mut total = 0.0;
    for i in 0..t.ratios.len() {
        for j in i + 1..t.ratios.len() {
            total += pair(hz * t.ratios[i], t.amps[i], hz * t.ratios[j], t.amps[j]);
        }
    }
    total
}

/// Roughness of a chord: every pair of overtones, across all voices. This is
/// the sum of `between` over the pairs of voices plus `within` for each.
pub fn chord(t: &Timbre, semis: &[f64]) -> f64 {
    let freqs: Vec<f64> = semis.iter().map(|s| hz(*s)).collect();
    let mut total = 0.0;
    for (i, f) in freqs.iter().enumerate() {
        total += within(t, *f);
        for g in &freqs[i + 1..] {
            total += between(t, *f, *g);
        }
    }
    total
}

/// One grid point of a field: grid indices of the free voices (unused
/// entries are 0) and the roughness there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub at: [u16; 3],
    pub value: f32,
}

/// A measure on a grid over the free voices, with one voice held at middle
/// C. Only the low-to-high wedge is kept: swapping voices changes nothing.
#[derive(Debug, Clone, Default)]
pub struct Field {
    /// Voices, counting the held one.
    pub n: usize,
    /// Grid spacing in semitones.
    pub step: f64,
    /// Grid points per axis.
    pub size: usize,
    pub samples: Vec<Sample>,
    pub min: f32,
    pub max: f32,
    /// Every grid point of the cube, `size^(n-1)` values; only the wedge is
    /// filled.
    dense: Vec<f32>,
}

impl Field {
    /// Grid points per axis and the exact spacing for a wanted spacing.
    pub fn grid(step: f64) -> (usize, f64) {
        let step = step.clamp(0.005, SPAN);
        let size = (SPAN / step).round() as usize + 1;
        (size, SPAN / (size - 1) as f64)
    }

    fn slot(&self, at: &[usize]) -> usize {
        at.iter().fold(0, |index, &a| index * self.size + a)
    }

    /// Fill a field for `n` voices (2 to 4) by asking for the value at each
    /// point of the wedge, given as grid indices of the free voices.
    pub fn from_fn(n: usize, step: f64, mut value: impl FnMut(&[usize]) -> f64) -> Field {
        let n = n.clamp(2, 4);
        let (size, step) = Field::grid(step);
        let mut out = Field {
            n,
            step,
            size,
            dense: vec![f32::NAN; size.pow(n as u32 - 1)],
            ..Field::default()
        };
        let (mut min, mut max) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut samples = Vec::new();
        for_each_wedge(n - 1, size, |at| {
            let v = value(at) as f32;
            min = min.min(v);
            max = max.max(v);
            let mut indices = [0u16; 3];
            for (slot, &a) in indices.iter_mut().zip(at) {
                *slot = a as u16;
            }
            samples.push(Sample { at: indices, value: v });
            let slot = out.slot(at);
            out.dense[slot] = v;
        });
        out.samples = samples;
        out.min = min;
        out.max = max;
        out
    }

    /// The value with the free voices at these grid indices (low to high).
    pub fn value_at(&self, at: &[usize]) -> f64 {
        self.dense[self.slot(at)] as f64
    }

    /// Where a value sits between the field's lowest and highest points,
    /// 0 to 1.
    pub fn normalised(&self, value: f64) -> f32 {
        let range = self.max - self.min;
        if range <= f32::EPSILON { 0.0 } else { ((value as f32 - self.min) / range).clamp(0.0, 1.0) }
    }

    /// The same share without the clamp: below 0 for a value under the
    /// lowest grid point, above 1 for one over the highest. Used when
    /// sliding a well between grid points, where the true minimum can be
    /// lower than any grid value; a clamped share would be flat there and
    /// the well would never leave the grid.
    pub fn share(&self, value: f64) -> f64 {
        let range = (self.max - self.min) as f64;
        if range <= f32::EPSILON as f64 { 0.0 } else { (value - self.min as f64) / range }
    }

    /// Mix a field where low is good (roughness) with one where high is good
    /// (harmonicity) into one cost between 0 and 1. Each is first rescaled
    /// to its own range, which is a choice: another rescaling would move the
    /// mixed wells. `w` = 0 is the first field alone, 1 the second alone.
    pub fn mix(low_good: &Field, high_good: &Field, w: f32) -> Field {
        assert_eq!((low_good.n, low_good.size), (high_good.n, high_good.size), "fields must share a grid");
        Field::from_fn(low_good.n, low_good.step, |at| {
            mixed_cost(
                low_good.normalised(low_good.value_at(at)),
                high_good.normalised(high_good.value_at(at)),
                w,
            ) as f64
        })
    }
}

/// The mixed cost of a point from its two shares, see `Field::mix`.
pub fn mixed_cost(low_good_share: f32, high_good_share: f32, w: f32) -> f32 {
    let w = w.clamp(0.0, 1.0);
    (1.0 - w) * low_good_share + w * (1.0 - high_good_share)
}

/// Visit every point of the wedge 0 <= a <= b <= ... < size.
fn for_each_wedge(free: usize, size: usize, mut visit: impl FnMut(&[usize])) {
    let mut at = vec![0usize; free];
    loop {
        visit(&at);
        // Advance the last index that can still grow; reset those after it.
        let mut k = free;
        loop {
            if k == 0 {
                return;
            }
            k -= 1;
            if at[k] + 1 < size {
                at[k] += 1;
                let value = at[k];
                for later in &mut at[k + 1..] {
                    *later = value;
                }
                break;
            }
        }
    }
}

/// Build the roughness field for `n` voices (2 to 4) on a grid of `step`
/// semitones. A chord's roughness is a sum over its pairs of voices, so it
/// is assembled from one table of two-voice values.
pub fn field(t: &Timbre, n: usize, step: f64) -> Field {
    let n = n.clamp(2, 4);
    let (size, step) = Field::grid(step);
    let freqs: Vec<f64> = (0..size).map(|i| hz(i as f64 * step)).collect();
    let own: Vec<f64> = freqs.iter().map(|f| within(t, *f)).collect();
    let mut table = vec![0.0; size * size];
    // With one free voice only the held voice's row is ever read.
    let rows = if n == 2 { 1 } else { size };
    for i in 0..rows {
        for j in i..size {
            let value = between(t, freqs[i], freqs[j]);
            table[i * size + j] = value;
            table[j * size + i] = value;
        }
    }
    Field::from_fn(n, step, |at| {
        let mut total = own[0];
        for (i, &a) in at.iter().enumerate() {
            total += own[a] + table[a];
            for &b in &at[i + 1..] {
                total += table[a * size + b];
            }
        }
        total
    })
}

/// A local minimum of the field: the free voices' pitches, the roughness
/// there, and whether it is only one voice doubling another at the unison or
/// octave.
#[derive(Debug, Clone, PartialEq)]
pub struct Well {
    pub semis: Vec<f64>,
    pub value: f64,
    pub doubling: bool,
}

fn is_doubling(semis: &[f64]) -> bool {
    let mut all = vec![0.0];
    all.extend_from_slice(semis);
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            let gap = (a - b).abs();
            if gap < 0.05 || (gap - 12.0).abs() < 0.05 {
                return true;
            }
        }
    }
    false
}

/// Slide a grid minimum to the true minimum nearby, one voice at a time.
fn refine(value_of: &impl Fn(&[f64]) -> f64, start: &[f64], step: f64) -> (Vec<f64>, f64) {
    let mut at = start.to_vec();
    let mut best = value_of(&at);
    let mut h = step / 2.0;
    while h > 1e-4 {
        let mut improved = false;
        for k in 0..at.len() {
            for direction in [-1.0, 1.0] {
                let mut trial = at.clone();
                trial[k] = (trial[k] + direction * h).clamp(0.0, SPAN);
                // Stay within one grid step of where the search began.
                if (trial[k] - start[k]).abs() > step {
                    continue;
                }
                let value = value_of(&trial);
                if value < best {
                    best = value;
                    at = trial;
                    improved = true;
                }
            }
        }
        if !improved {
            h /= 2.0;
        }
    }
    (at, best)
}

/// The wells of a roughness field, smoothest first.
pub fn wells(t: &Timbre, field: &Field) -> Vec<Well> {
    wells_with(field, usize::MAX, |semis| {
        let mut all = vec![0.0];
        all.extend_from_slice(semis);
        chord(t, &all)
    })
}

/// The wells of any field, lowest first. `exact` gives the field's value
/// between grid points, from the free voices' pitches in semitones, and is
/// used to slide the `refine` lowest grid minima to the true ones. Any
/// further minima are kept where the grid found them, accurate to one grid
/// step: sliding is the slow part, and only the lowest wells are shown.
pub fn wells_with(
    field: &Field,
    refine_limit: usize,
    exact: impl Fn(&[f64]) -> f64,
) -> Vec<Well> {
    let free = field.n - 1;
    let size = field.size as isize;
    let mut minima: Vec<(f64, Vec<f64>)> = Vec::new();
    let offsets = 3usize.pow(free as u32);
    for_each_wedge(free, field.size, |at| {
        let here = field.value_at(at);
        let mut neighbour = vec![0usize; free];
        for code in 0..offsets {
            let mut c = code;
            let mut inside = true;
            let mut earlier = None;
            for k in 0..free {
                let delta = (c % 3) as isize - 1;
                c /= 3;
                let index = at[k] as isize + delta;
                if index < 0 || index >= size {
                    inside = false;
                    break;
                }
                neighbour[k] = index as usize;
                if earlier.is_none() && delta != 0 {
                    earlier = Some(delta < 0);
                }
            }
            let Some(earlier) = earlier else { continue }; // the point itself
            if !inside || neighbour.windows(2).any(|w| w[0] > w[1]) {
                continue;
            }
            let there = field.value_at(&neighbour);
            // On a flat floor only one point counts as the minimum.
            if there < here || (there == here && earlier) {
                return;
            }
        }
        minima.push((here, at.iter().map(|&a| a as f64 * field.step).collect()));
    });
    minima.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut found: Vec<Well> = Vec::new();
    for (rank, (grid_value, start)) in minima.into_iter().enumerate() {
        let (mut semis, value) =
            if rank < refine_limit { refine(&exact, &start, field.step) } else { (start, grid_value) };
        semis.sort_by(f64::total_cmp);
        if found.iter().any(|w| w.semis.iter().zip(&semis).all(|(a, b)| (a - b).abs() < 0.02)) {
            continue;
        }
        found.push(Well { doubling: is_doubling(&semis), semis, value });
    }
    found.sort_by(|a, b| a.value.total_cmp(&b.value));
    found
}

const RATIOS: [(u32, u32); 20] = [
    (1, 1), (16, 15), (10, 9), (9, 8), (8, 7), (7, 6), (6, 5), (5, 4), (9, 7), (4, 3),
    (7, 5), (10, 7), (3, 2), (8, 5), (5, 3), (7, 4), (16, 9), (9, 5), (15, 8), (2, 1),
];

/// The nearest simple ratio to an interval, and how far the interval is from
/// it in semitones (positive = wider than the ratio). A label, not a claim.
pub fn nearest_ratio(semis: f64) -> (u32, u32, f64) {
    let size = |(p, q): (u32, u32)| 12.0 * (p as f64 / q as f64).log2();
    let best = RATIOS
        .iter()
        .copied()
        .min_by(|a, b| (size(*a) - semis).abs().total_cmp(&(size(*b) - semis).abs()))
        .unwrap_or((1, 1));
    (best.0, best.1, semis - size(best))
}

/// A chord with a name, given either as whole-number frequency ratios from
/// its lowest note or as piano notes in semitones above its lowest note.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Named {
    pub name: &'static str,
    pub ratios: &'static [u32],
    pub piano: &'static [f64],
}

/// Named chords to mark on the landscape. The names and ratios are from the
/// owner's "Named Chords and Consonance Models: Master List" (2026-11-29),
/// which is recalled from memory and unchecked; the piano triads and
/// sevenths are added for comparison. A label, not a source.
pub const NAMED: &[Named] = &[
    Named { name: "Open fifth 2:3:4", ratios: &[2, 3, 4], piano: &[] },
    Named { name: "Just major triad 4:5:6", ratios: &[4, 5, 6], piano: &[] },
    Named { name: "Just minor triad 10:12:15", ratios: &[10, 12, 15], piano: &[] },
    Named { name: "Barbados triad 10:13:15", ratios: &[10, 13, 15], piano: &[] },
    Named { name: "Bohlen-Pierce triad 3:5:7", ratios: &[3, 5, 7], piano: &[] },
    Named { name: "Harmonic seventh 4:5:6:7", ratios: &[4, 5, 6, 7], piano: &[] },
    Named { name: "Naturklang 1:2:3:4:5", ratios: &[1, 2, 3, 4, 5], piano: &[] },
    Named { name: "Harmonic ninth 4:5:6:7:9", ratios: &[4, 5, 6, 7, 9], piano: &[] },
    Named { name: "Piano major triad", ratios: &[], piano: &[4.0, 7.0] },
    Named { name: "Piano minor triad", ratios: &[], piano: &[3.0, 7.0] },
    Named { name: "Piano augmented triad", ratios: &[], piano: &[4.0, 8.0] },
    Named { name: "Piano dominant seventh", ratios: &[], piano: &[4.0, 7.0, 10.0] },
    Named { name: "Piano diminished seventh", ratios: &[], piano: &[3.0, 6.0, 9.0] },
    Named { name: "Mu chord C D E G", ratios: &[], piano: &[2.0, 4.0, 7.0] },
    Named { name: "Dream chord G C C# D", ratios: &[], piano: &[5.0, 6.0, 7.0] },
];

/// The named chords with `n` voices that fit the region (all notes within
/// the octave above the lowest), as the free voices' pitches in semitones.
pub fn named_chords(n: usize) -> Vec<(&'static str, Vec<f64>)> {
    NAMED
        .iter()
        .filter_map(|chord| {
            let semis: Vec<f64> = match chord.ratios.split_first() {
                Some((lowest, rest)) => {
                    rest.iter().map(|r| 12.0 * (*r as f64 / *lowest as f64).log2()).collect()
                }
                None => chord.piano.to_vec(),
            };
            let fits = semis.len() + 1 == n
                && semis.iter().all(|s| (0.0..=SPAN + 1e-9).contains(s))
                && semis.windows(2).all(|w| w[0] <= w[1]);
            fits.then_some((chord.name, semis))
        })
        .collect()
}

/// The roughness one more voice would feel against `notes` as it sweeps the
/// octave above the held pitch: `steps + 1` points of (pitch, roughness).
/// The notes' roughness with each other is left out; it does not change as
/// the probe moves.
pub fn probe(t: &Timbre, notes: &[f64], steps: usize) -> Vec<(f64, f64)> {
    if notes.is_empty() {
        return Vec::new();
    }
    let steps = steps.max(1);
    let freqs: Vec<f64> = notes.iter().map(|s| hz(*s)).collect();
    (0..=steps)
        .map(|k| {
            let semis = SPAN * k as f64 / steps as f64;
            let f = hz(semis);
            (semis, freqs.iter().map(|g| between(t, f, *g)).sum())
        })
        .collect()
}

/// A dip of a probe curve. `depth` is its drop below the lower of the two
/// peaks beside it (at an end of the curve, the one peak there is).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dip {
    pub semis: f64,
    pub value: f64,
    pub depth: f64,
}

/// The dips of a curve, in rising pitch order.
pub fn dips(curve: &[(f64, f64)]) -> Vec<Dip> {
    let last = match curve.len() {
        0 | 1 => return Vec::new(),
        len => len - 1,
    };
    let value = |i: usize| curve[i].1;
    let mut at: Vec<usize> = Vec::new();
    for i in 0..=last {
        let left_ok = i == 0 || value(i) < value(i - 1);
        let right_ok = i == last || value(i) <= value(i + 1);
        if left_ok && right_ok {
            at.push(i);
        }
    }
    let peak = |from: usize, to: usize| (from..=to).map(value).fold(f64::NEG_INFINITY, f64::max);
    at.iter()
        .enumerate()
        .map(|(k, &i)| {
            let left = if i == 0 { None } else { Some(peak(if k == 0 { 0 } else { at[k - 1] }, i)) };
            let right =
                if i == last { None } else { Some(peak(i, at.get(k + 1).copied().unwrap_or(last))) };
            let rim = match (left, right) {
                (Some(l), Some(r)) => l.min(r),
                (Some(only), None) | (None, Some(only)) => only,
                (None, None) => value(i),
            };
            Dip { semis: curve[i].0, value: value(i), depth: rim - value(i) }
        })
        .collect()
}

/// The notes of several chords sounding together: MIDI numbers turned into
/// semitones above the held voice, each pitch once, rising.
pub fn stack(chords: &[Vec<i32>]) -> Vec<f64> {
    let mut pitches: Vec<i32> = chords.iter().flatten().copied().collect();
    pitches.sort_unstable();
    pitches.dedup();
    pitches.iter().map(|p| *p as f64 - HELD_MIDI).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_timbre() -> Timbre {
        Timbre::harmonic(7, 0.88)
    }

    fn ratio(p: f64, q: f64) -> f64 {
        12.0 * (p / q).log2()
    }

    #[test]
    fn pair_matches_hand_value() {
        let s = 0.24 / (0.0207 * 440.0 + 18.96);
        let expected = 5.0 * (-3.51 * s * 26.0_f64).exp() - 5.0 * (-5.75 * s * 26.0_f64).exp();
        assert!((pair(440.0, 1.0, 466.0, 1.0) - expected).abs() < 1e-12);
        assert!(expected > 0.0);
        assert_eq!(pair(440.0, 1.0, 466.0, 0.5), pair(466.0, 0.5, 440.0, 1.0));
        assert!((pair(440.0, 1.0, 466.0, 0.5) - 0.5 * expected).abs() < 1e-12);
        assert_eq!(pair(440.0, 1.0, 440.0, 1.0), 0.0);
    }

    #[test]
    fn chord_is_sum_of_pairs() {
        let t = default_timbre();
        let semis = [0.0, 3.86, 7.02, 9.69];
        let mut expected = 0.0;
        for i in 0..4 {
            expected += within(&t, hz(semis[i]));
            for j in i + 1..4 {
                expected += between(&t, hz(semis[i]), hz(semis[j]));
            }
        }
        assert!((chord(&t, &semis) - expected).abs() < 1e-9);
        let reversed: Vec<f64> = semis.iter().rev().copied().collect();
        assert!((chord(&t, &reversed) - expected).abs() < 1e-9);
    }

    #[test]
    fn two_voice_wells_sit_on_simple_ratios() {
        let t = default_timbre();
        let found = wells(&t, &field(&t, 2, 0.05));
        for (p, q) in [(3.0, 2.0), (4.0, 3.0), (5.0, 4.0), (6.0, 5.0), (5.0, 3.0)] {
            let target = ratio(p, q);
            assert!(
                found.iter().any(|w| (w.semis[0] - target).abs() < 0.02),
                "no well at {p}:{q} ({target:.3}); wells: {found:?}"
            );
        }
        let first = found.iter().find(|w| !w.doubling).expect("a well that is not a doubling");
        assert!((first.semis[0] - ratio(3.0, 2.0)).abs() < 0.02, "smoothest is {first:?}");
        // The unison and the octave are wells too, and are marked as doublings.
        assert!(found.iter().any(|w| w.doubling && (w.semis[0] - 12.0).abs() < 0.02));
    }

    #[test]
    fn just_major_triad_is_a_well() {
        let t = default_timbre();
        let found = wells(&t, &field(&t, 3, 0.05));
        assert!(
            found
                .iter()
                .any(|w| (w.semis[0] - 3.863).abs() < 0.03 && (w.semis[1] - 7.020).abs() < 0.03),
            "no well at 4:5:6"
        );
        assert!(found.windows(2).all(|w| w[0].value <= w[1].value));
    }

    #[test]
    fn field_matches_chord() {
        let t = default_timbre();
        let f = field(&t, 4, 0.5);
        assert_eq!(f.samples.len(), 2925);
        assert!(f.samples.iter().all(|s| s.at[0] <= s.at[1] && s.at[1] <= s.at[2]));
        for sample in f.samples.iter().step_by(97) {
            let semis: Vec<f64> = std::iter::once(0.0)
                .chain(sample.at.iter().map(|a| *a as f64 * f.step))
                .collect();
            let exact = chord(&t, &semis);
            assert!((sample.value as f64 - exact).abs() <= 1e-4 * exact.abs().max(1.0));
        }
        assert!(f.min < f.max);
    }

    #[test]
    fn probe_of_one_note_has_the_two_voice_wells() {
        let t = default_timbre();
        let found = dips(&probe(&t, &[0.0], 2400));
        for (p, q) in [(3.0, 2.0), (4.0, 3.0), (5.0, 4.0)] {
            let target = ratio(p, q);
            assert!(
                found.iter().any(|d| (d.semis - target).abs() < 0.02 && d.depth > 0.0),
                "no dip at {p}:{q}"
            );
        }
        // The unison and octave ends are dips as well.
        assert!(found.first().is_some_and(|d| d.semis == 0.0));
        assert!(found.last().is_some_and(|d| d.semis == 12.0));
        assert!(found.windows(2).all(|w| w[0].semis < w[1].semis));
    }

    #[test]
    fn dip_depth_is_measured_from_the_lower_rim() {
        let curve = [(0.0, 5.0), (1.0, 1.0), (2.0, 3.0), (3.0, 2.0), (4.0, 9.0)];
        let found = dips(&curve);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].semis, found[0].depth), (1.0, 2.0)); // rims 5 and 3
        assert_eq!((found[1].semis, found[1].depth), (3.0, 1.0)); // rims 3 and 9
        assert!(dips(&[]).is_empty());
        assert!(probe(&default_timbre(), &[], 100).is_empty());
    }

    #[test]
    fn pure_sine_has_no_crash() {
        let t = Timbre::harmonic(1, 0.88);
        let f = field(&t, 3, 0.25);
        assert!(f.max >= f.min);
        let found = wells(&t, &f);
        assert!(found.iter().all(|w| w.value.is_finite()));
        assert_eq!(f.normalised(f.min as f64), 0.0);
    }

    #[test]
    fn timbres_have_the_stated_overtones() {
        assert_eq!(Timbre::harmonic(3, 0.5).ratios, vec![1.0, 2.0, 3.0]);
        assert_eq!(Timbre::harmonic(3, 0.5).amps, vec![1.0, 0.5, 0.25]);
        assert_eq!(Timbre::odd(3, 1.0).ratios, vec![1.0, 3.0, 5.0]);
        let stretched = Timbre::stretched(4, 1.0, 2.1);
        assert!((stretched.ratios[1] - 2.1).abs() < 1e-12);
        assert!((stretched.ratios[3] - 4.41).abs() < 1e-9);
        assert_eq!(Timbre::stretched(3, 1.0, 2.0).ratios[2], 2f64.powf(3f64.log2()));
    }

    #[test]
    fn named_chords_fit_the_region() {
        let triads = named_chords(3);
        let just = triads.iter().find(|c| c.0 == "Just major triad 4:5:6").expect("4:5:6");
        assert!((just.1[0] - ratio(5.0, 4.0)).abs() < 1e-9);
        assert!((just.1[1] - ratio(3.0, 2.0)).abs() < 1e-9);
        // 3:5:7 spans more than an octave, so it is left out.
        assert!(triads.iter().all(|c| !c.0.starts_with("Bohlen")));
        assert!(triads.iter().any(|c| c.0 == "Piano augmented triad" && c.1 == vec![4.0, 8.0]));
        let sevenths = named_chords(4);
        assert!(sevenths.iter().any(|c| c.0 == "Harmonic seventh 4:5:6:7"));
        for n in 2..=6 {
            for (name, semis) in named_chords(n) {
                assert_eq!(semis.len(), n - 1, "{name}");
                assert!(semis.iter().all(|s| (0.0..=12.0 + 1e-9).contains(s)), "{name}");
            }
        }
        // The five-note chords reach past the octave, so nothing has 5 voices.
        assert!(named_chords(5).is_empty());
    }

    #[test]
    fn a_well_below_every_grid_value_is_still_refined() {
        // One valley whose floor, at 3.37, lies between grid points.
        let valley = |x: f64| (x - 3.37) * (x - 3.37);
        let grid = Field::from_fn(2, 0.25, |at| valley(at[0] as f64 * 0.25));
        assert!(grid.share(valley(3.37)) < 0.0);
        assert_eq!(grid.normalised(valley(3.37)), 0.0);
        assert!(grid.share(grid.max as f64 + 1.0) > 1.0);
        let found = wells_with(&grid, usize::MAX, |s| grid.share(valley(s[0])));
        let lowest = &found[0];
        assert!((lowest.semis[0] - 3.37).abs() < 1e-3, "lowest well at {}", lowest.semis[0]);
        // With the clamped share the same well cannot leave its grid point.
        let stuck = wells_with(&grid, usize::MAX, |s| grid.normalised(valley(s[0])) as f64);
        assert!((stuck[0].semis[0] - 3.37).abs() > 0.05);
    }

    #[test]
    fn stack_keeps_each_pitch_once() {
        assert_eq!(stack(&[vec![60, 64, 67], vec![60, 65, 69]]), vec![0.0, 4.0, 5.0, 7.0, 9.0]);
        assert!(stack(&[]).is_empty());
    }

    #[test]
    fn nearest_ratio_reports_offset() {
        let (p, q, off) = nearest_ratio(7.0);
        assert_eq!((p, q), (3, 2));
        assert!((off + 0.01955).abs() < 1e-3);
        assert_eq!(nearest_ratio(12.0).0, 2);
    }
}
