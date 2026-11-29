//! Geometry of N-voice chord space.
//!
//! A chord is a point whose coordinates are its voices' pitches (MIDI
//! numbers, 12 per octave). The folded space identifies octave shifts and
//! voice order, so each chord appears once. All maps to drawing coordinates
//! are orthonormal and never rescaled per axis, so inside the folded shape a
//! drawn distance is the Euclidean size of the voice movement. The shape's
//! two transposition ends are the same face: a movement that crosses it
//! leaves one end and re-enters at the other, so two chords drawn far apart
//! across that join can be close (see `sample_path`).

/// Orthonormal basis of voice space. Row 0 is the transposition direction
/// (all voices moving together); rows 1.. span the chord-quality directions.
pub fn basis(n: usize) -> Vec<Vec<f64>> {
    let mut rows = vec![vec![1.0 / (n as f64).sqrt(); n]];
    for k in 1..n {
        let scale = ((k * (k + 1)) as f64).sqrt();
        let mut row = vec![0.0; n];
        for slot in row.iter_mut().take(k) {
            *slot = 1.0 / scale;
        }
        row[k] = -(k as f64) / scale;
        rows.push(row);
    }
    rows
}

/// Canonical representative of a chord under octave shifts and reordering:
/// sorted ascending, spanning at most an octave, summing to [0, 12).
pub fn fold(pitches: &[f64]) -> Vec<f64> {
    let mut v: Vec<f64> = pitches
        .iter()
        .map(|p| {
            let r = p.rem_euclid(12.0);
            // rem_euclid can round up to exactly 12 for tiny negatives.
            if r >= 12.0 { 0.0 } else { r }
        })
        .collect();
    v.sort_by(f64::total_cmp);
    let sum: f64 = v.iter().sum();
    let turns = (sum / 12.0).floor() as usize;
    for _ in 0..turns.min(v.len()) {
        let top = v.pop().expect("chord has at least one voice") - 12.0;
        v.insert(0, top);
    }
    v
}

/// Identity of a folded chord, for equality checks and lookups.
pub fn fold_key(pitches: &[f64]) -> String {
    fold(pitches)
        .iter()
        .map(|p| format!("{:.6}", (p * 1e6).round() / 1e6 + 0.0))
        .collect::<Vec<_>>()
        .join(",")
}

/// Coordinates of a chord in the basis, relative to `origin`.
/// Index 0 is transposition; 1.. are chord quality.
pub fn coords(pitches: &[f64], origin: &[f64]) -> Vec<f64> {
    let n = pitches.len();
    basis(n)
        .iter()
        .map(|row| {
            row.iter()
                .zip(pitches.iter().zip(origin))
                .map(|(b, (p, o))| b * (p - o))
                .sum()
        })
        .collect()
}

/// Centre of the folded shape: the chord dividing the octave evenly, with
/// pitches summing to 6.
pub fn folded_origin(n: usize) -> Vec<f64> {
    let nf = n as f64;
    (0..n)
        .map(|i| 6.0 / nf + 12.0 * (i as f64 - (nf - 1.0) / 2.0) / nf)
        .collect()
}

/// Which voicings the raw view shows for a voice count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawRange {
    pub low: i32,
    pub high: i32,
    /// Only low-to-high voicings (every ordering would be too many points).
    pub sorted_only: bool,
}

pub fn raw_range(n: usize) -> RawRange {
    match n {
        0..=3 => RawRange { low: 48, high: 72, sorted_only: false },
        4 => RawRange { low: 48, high: 72, sorted_only: true },
        _ => RawRange { low: 54, high: 66, sorted_only: true },
    }
}

pub fn raw_origin(n: usize) -> Vec<f64> {
    let r = raw_range(n);
    vec![(r.low + r.high) as f64 / 2.0; n]
}

/// Every integer voicing in the raw view for a voice count.
pub fn enumerate(n: usize) -> Vec<Vec<i32>> {
    let range = raw_range(n);
    let mut out = Vec::new();
    let mut current = Vec::with_capacity(n);
    fn walk(n: usize, range: RawRange, current: &mut Vec<i32>, out: &mut Vec<Vec<i32>>) {
        if current.len() == n {
            out.push(current.clone());
            return;
        }
        let start = match (range.sorted_only, current.last()) {
            (true, Some(&last)) => last,
            _ => range.low,
        };
        for p in start..=range.high {
            current.push(p);
            walk(n, range, current, out);
            current.pop();
        }
    }
    walk(n, range, &mut current, &mut out);
    out
}

/// Which basis coordinate goes on which display axis. The first three are
/// drawn (x, y, z); the rest are hidden until rotated in. Transposition is
/// vertical for 3 voices and the first hidden direction for 4 or more.
pub fn draw_order(n: usize) -> Vec<usize> {
    match n {
        0 | 1 => (0..n).collect(),
        2 => vec![1, 0],
        3 => vec![1, 0, 2],
        _ => [1, 2, 3, 0, 4, 5][..n.min(6)].to_vec(),
    }
}

/// Number of rotation angles for a voice count: one per (hidden axis, drawn
/// axis) pair.
pub fn angle_count(n: usize) -> usize {
    3 * n.saturating_sub(3)
}

/// Coordinates reordered for display and rotated by the hidden-plane angles.
/// The rotation is rigid, so lengths are preserved.
pub fn rotate(coords: &[f64], angles: &[f64]) -> Vec<f64> {
    let n = coords.len();
    let mut v: Vec<f64> = draw_order(n).iter().map(|&i| coords[i]).collect();
    for hidden in 3..n {
        for drawn in 0..3 {
            let angle = angles.get((hidden - 3) * 3 + drawn).copied().unwrap_or(0.0);
            if angle == 0.0 {
                continue;
            }
            let (s, c) = angle.sin_cos();
            let (a, b) = (v[drawn], v[hidden]);
            v[drawn] = c * a - s * b;
            v[hidden] = s * a + c * b;
        }
    }
    v
}

/// Drawn position: the first three rotated coordinates.
pub fn project(coords: &[f64], angles: &[f64]) -> [f64; 3] {
    let v = rotate(coords, angles);
    [
        v.first().copied().unwrap_or(0.0),
        v.get(1).copied().unwrap_or(0.0),
        v.get(2).copied().unwrap_or(0.0),
    ]
}

#[derive(Debug, Clone, PartialEq)]
pub struct VoiceLeading {
    /// Total semitones moved, summed over voices.
    pub distance: f64,
    /// Signed movement of each voice of `a`.
    pub moves: Vec<f64>,
}

/// Smallest total movement from `a` to any octave and voice arrangement of
/// `b`. Tries every pairing of voices; each voice takes its shortest way
/// round the octave.
pub fn voice_leading(a: &[f64], b: &[f64]) -> VoiceLeading {
    let n = a.len().min(b.len());
    let mut best = VoiceLeading { distance: f64::INFINITY, moves: vec![0.0; n] };
    let mut perm: Vec<usize> = (0..n).collect();
    permute(&mut perm, 0, &mut |p| {
        let moves: Vec<f64> = (0..n)
            .map(|i| (b[p[i]] - a[i] + 6.0).rem_euclid(12.0) - 6.0)
            .collect();
        let distance: f64 = moves.iter().map(|m| m.abs()).sum();
        if distance < best.distance - 1e-12 {
            best = VoiceLeading { distance, moves };
        }
    });
    if n == 0 {
        best.distance = 0.0;
    }
    best
}

fn permute(items: &mut Vec<usize>, start: usize, visit: &mut impl FnMut(&[usize])) {
    if start >= items.len() {
        visit(items);
        return;
    }
    for i in start..items.len() {
        items.swap(start, i);
        permute(items, start + 1, visit);
        items.swap(start, i);
    }
}

/// The path of a voice leading through the folded space, as polylines of
/// coordinate vectors. The path is continuous across the mirror walls and is
/// broken where it leaves one end of the shape and re-enters at the other.
pub fn sample_path(from: &[f64], moves: &[f64], steps: usize) -> Vec<Vec<Vec<f64>>> {
    let n = from.len();
    let origin = folded_origin(n);
    let wrap = 6.0 / (n as f64).sqrt();
    let steps = steps.max(1);
    let mut lines: Vec<Vec<Vec<f64>>> = vec![Vec::new()];
    let mut previous: Option<f64> = None;
    for step in 0..=steps {
        let t = step as f64 / steps as f64;
        let chord: Vec<f64> = from.iter().zip(moves).map(|(p, m)| p + t * m).collect();
        let c = coords(&fold(&chord), &origin);
        if let Some(prev) = previous
            && (c[0] - prev).abs() > wrap
        {
            lines.push(Vec::new());
        }
        previous = Some(c[0]);
        lines.last_mut().expect("at least one line").push(c);
    }
    lines
}

/// Outline of the folded shape as line segments between coordinate vectors.
///
/// A slice across the shape at one transposition is a simplex whose corners
/// are the chords with every voice on one note (some an octave up). The
/// outline is that simplex at both ends of the transposition range plus the
/// edges joining them: a strip for 2 voices, a triangular prism for 3, a
/// tetrahedral prism for 4.
pub fn folded_guide(n: usize) -> Vec<(Vec<f64>, Vec<f64>)> {
    let origin = folded_origin(n);
    let corner = |sum: f64, raised: usize| -> Vec<f64> {
        let low = (sum - 12.0 * raised as f64) / n as f64;
        let chord: Vec<f64> = (0..n)
            .map(|i| if i >= n - raised { low + 12.0 } else { low })
            .collect();
        coords(&chord, &origin)
    };
    let mut segments = Vec::new();
    for sum in [0.0, 12.0] {
        for a in 0..n {
            for b in a + 1..n {
                segments.push((corner(sum, a), corner(sum, b)));
            }
        }
    }
    for a in 0..n {
        segments.push((corner(0.0, a), corner(12.0, a)));
    }
    segments
}

/// A progression placed in voice space: the first chord as given, each later
/// chord reached from the one before by its smallest voice leading.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Placed {
    /// One voicing per chord; voice i is the same voice throughout.
    pub voicings: Vec<Vec<f64>>,
    /// Movement of each voice into chord i+1.
    pub moves: Vec<Vec<f64>>,
    /// Total semitones moved into chord i+1.
    pub distances: Vec<f64>,
}

pub fn place_progression(chords: &[Vec<f64>]) -> Placed {
    let mut placed = Placed::default();
    for chord in chords {
        match placed.voicings.last() {
            None => placed.voicings.push(chord.clone()),
            Some(previous) => {
                let vl = voice_leading(previous, chord);
                let next = previous.iter().zip(&vl.moves).map(|(p, m)| p + m).collect();
                placed.voicings.push(next);
                placed.moves.push(vl.moves);
                placed.distances.push(vl.distance);
            }
        }
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const EPS: f64 = 1e-9;

    fn f(p: &[i32]) -> Vec<f64> {
        p.iter().map(|&x| x as f64).collect()
    }

    fn tuples(n: usize) -> Vec<Vec<f64>> {
        let mut out = vec![vec![]];
        for _ in 0..n {
            out = out
                .into_iter()
                .flat_map(|t: Vec<f64>| {
                    (0..12).map(move |p| {
                        let mut t = t.clone();
                        t.push(p as f64);
                        t
                    })
                })
                .collect();
        }
        out
    }

    fn dist(a: &[f64], b: &[f64]) -> f64 {
        a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt()
    }

    #[test]
    fn basis_is_orthonormal() {
        for n in 2..=6 {
            let b = basis(n);
            for i in 0..n {
                for j in 0..n {
                    let dot: f64 = b[i].iter().zip(&b[j]).map(|(x, y)| x * y).sum();
                    let want = if i == j { 1.0 } else { 0.0 };
                    assert!((dot - want).abs() < EPS, "n={n} rows {i},{j}: {dot}");
                }
            }
        }
    }

    #[test]
    fn fold_ignores_octave_order_and_sign() {
        let k = fold_key(&f(&[0, 4, 7]));
        assert_eq!(fold_key(&f(&[64, 79, 60])), k);
        assert_eq!(fold_key(&f(&[-8, -5, -12])), k);
        assert_eq!(fold_key(&f(&[127, 124, 120])), k);
    }

    #[test]
    fn fold_result_is_sorted_within_an_octave_and_sums_below_12() {
        for n in [3, 4] {
            for t in tuples(n) {
                let v = fold(&t);
                assert!(v.windows(2).all(|w| w[0] <= w[1]), "{t:?} -> {v:?}");
                assert!(v[n - 1] - v[0] <= 12.0 + EPS, "{t:?} -> {v:?}");
                let sum: f64 = v.iter().sum();
                assert!((0.0..12.0).contains(&sum), "{t:?} -> {v:?}");
            }
        }
    }

    #[test]
    fn fold_keeps_unisons() {
        assert_eq!(fold(&f(&[60, 60, 67])), vec![0.0, 0.0, 7.0]);
        // Sum 14 wraps once: the top voice drops an octave.
        assert_eq!(fold(&f(&[67, 67, 60])), vec![-5.0, 0.0, 7.0]);
    }

    #[test]
    fn folded_chord_counts() {
        let count = |n| tuples(n).iter().map(|t| fold_key(t)).collect::<HashSet<_>>().len();
        assert_eq!(count(2), 78);
        assert_eq!(count(3), 364);
        assert_eq!(count(4), 1365);
    }

    #[test]
    fn augmented_triads_sit_on_the_centre_line() {
        let origin = folded_origin(3);
        let mut heights = Vec::new();
        for root in 0..4 {
            let c = coords(&fold(&f(&[root, root + 4, root + 8])), &origin);
            assert!(c[1].abs() < EPS && c[2].abs() < EPS, "root {root}: {c:?}");
            heights.push(c[0]);
        }
        heights.sort_by(f64::total_cmp);
        for w in heights.windows(2) {
            assert!((w[1] - w[0] - 3f64.sqrt()).abs() < EPS, "{heights:?}");
        }
    }

    #[test]
    fn diminished_sevenths_sit_at_the_centre() {
        let c = coords(&fold(&f(&[0, 3, 6, 9])), &folded_origin(4));
        assert!(c[1..].iter().all(|x| x.abs() < EPS), "{c:?}");
    }

    #[test]
    fn voice_leading_distances() {
        let d = |a: &[i32], b: &[i32]| voice_leading(&f(a), &f(b)).distance;
        assert_eq!(d(&[60, 64, 67], &[60, 63, 67]), 1.0); // C to Cm
        assert_eq!(d(&[60, 64, 67], &[65, 68, 72]), 2.0); // C to Fm
        assert_eq!(d(&[62, 65, 69, 72], &[67, 71, 74, 77]), 3.0); // Dm7 to G7
        assert_eq!(d(&[67, 71, 74, 77], &[60, 64, 67, 71]), 3.0); // G7 to Cmaj7
        assert_eq!(d(&[60, 64, 67], &[60, 64, 67]), 0.0);
    }

    #[test]
    fn voice_leading_moves_land_on_the_target() {
        let cases: [(&[i32], &[i32]); 3] = [
            (&[60, 64, 67], &[65, 68, 72]),
            (&[62, 65, 69, 72], &[67, 71, 74, 77]),
            (&[60, 64, 67, 71, 74], &[53, 57, 60, 64, 67]),
        ];
        for (a, b) in cases {
            let (a, b) = (f(a), f(b));
            let vl = voice_leading(&a, &b);
            let landed: Vec<f64> = a.iter().zip(&vl.moves).map(|(p, m)| p + m).collect();
            assert_eq!(fold_key(&landed), fold_key(&b));
            let total: f64 = vl.moves.iter().map(|m| m.abs()).sum();
            assert!((total - vl.distance).abs() < EPS);
        }
    }

    #[test]
    fn drawn_distance_equals_movement() {
        let origin = folded_origin(3);
        let c = coords(&fold(&f(&[60, 64, 67])), &origin);
        let cm = coords(&fold(&f(&[60, 63, 67])), &origin);
        assert!((dist(&c, &cm) - 1.0).abs() < EPS);
        // Projection to the screen keeps that length for 3 voices.
        let (pc, pcm) = (project(&c, &[]), project(&cm, &[]));
        assert!((dist(&pc, &pcm) - 1.0).abs() < EPS);
    }

    #[test]
    fn chords_across_the_join_are_close_but_drawn_far_apart() {
        // C major to C augmented is one semitone, but the augmented triad's
        // pitches sum to 12, so it sits at the other end of the prism.
        let (c, aug) = (f(&[60, 64, 67]), f(&[60, 64, 68]));
        let vl = voice_leading(&c, &aug);
        assert_eq!(vl.distance, 1.0);
        let origin = folded_origin(3);
        let drawn = dist(&coords(&fold(&c), &origin), &coords(&fold(&aug), &origin));
        assert!(drawn > 6.0, "{drawn}");
        // The path shows it honestly: it breaks at the join.
        assert_eq!(sample_path(&c, &vl.moves, 24).len(), 2);
    }

    #[test]
    fn rotation_preserves_length() {
        let c = coords(&f(&[60, 64, 67, 70]), &raw_origin(4));
        let len = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
        let turned = rotate(&c, &[0.3, -1.1, 2.0]);
        assert!((len(&turned) - len(&c)).abs() < EPS);
        // With no rotation the hidden coordinate is transposition.
        assert!((rotate(&c, &[0.0; 3])[3] - c[0]).abs() < EPS);
        let c6 = coords(&f(&[60, 62, 64, 65, 67, 69]), &raw_origin(6));
        let turned = rotate(&c6, &[0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9]);
        assert!((len(&turned) - len(&c6)).abs() < EPS);
    }

    #[test]
    fn sample_path_breaks_only_at_the_wrap() {
        let c = f(&[60, 64, 67]);
        // C to C minor stays inside the shape.
        assert_eq!(sample_path(&c, &[0.0, -1.0, 0.0], 24).len(), 1);
        // C to D flat (every voice up one) leaves the top and re-enters below.
        let lines = sample_path(&c, &[1.0, 1.0, 1.0], 24);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines.iter().map(Vec::len).sum::<usize>(), 25);
    }

    #[test]
    fn guide_is_a_prism_that_contains_every_chord() {
        assert_eq!(folded_guide(2).len(), 4);
        assert_eq!(folded_guide(3).len(), 9);
        assert_eq!(folded_guide(4).len(), 16);
        // Prism uprights run the full transposition range and nothing else.
        let upright = folded_guide(3).pop().unwrap();
        assert!((upright.1[0] - upright.0[0] - 12.0 / 3f64.sqrt()).abs() < EPS);
        assert!(dist(&upright.0[1..], &upright.1[1..]) < EPS);
        // Every folded triad lies inside the triangle spanned by the corners.
        let corners: Vec<Vec<f64>> = (0..3).map(|i| folded_guide(3)[6 + i].0.clone()).collect();
        let side = |p: &[f64], a: &[f64], b: &[f64]| {
            (b[1] - a[1]) * (p[2] - a[2]) - (b[2] - a[2]) * (p[1] - a[1])
        };
        let origin = folded_origin(3);
        for t in tuples(3) {
            let p = coords(&fold(&t), &origin);
            let s: Vec<f64> = (0..3)
                .map(|i| side(&p, &corners[i], &corners[(i + 1) % 3]))
                .collect();
            let inside = s.iter().all(|x| *x >= -1e-6) || s.iter().all(|x| *x <= 1e-6);
            assert!(inside, "{t:?} outside the prism: {s:?}");
        }
    }

    #[test]
    fn progression_is_placed_by_smallest_movement() {
        let placed = place_progression(&[
            f(&[62, 65, 69, 72]),
            f(&[67, 71, 74, 77]),
            f(&[60, 64, 67, 71]),
        ]);
        assert_eq!(placed.distances, vec![3.0, 3.0]);
        assert_eq!(placed.voicings[1], f(&[62, 65, 67, 71]));
        assert_eq!(placed.voicings[2], f(&[60, 64, 67, 71]));
        assert_eq!(place_progression(&[]), Placed::default());
    }

    #[test]
    fn enumerate_sizes() {
        assert_eq!(enumerate(2).len(), 625);
        assert_eq!(enumerate(3).len(), 15625);
        assert_eq!(enumerate(4).len(), 20475);
        assert_eq!(enumerate(5).len(), 6188);
        assert_eq!(enumerate(6).len(), 18564);
    }

    #[test]
    fn every_folded_chord_appears_in_the_raw_set() {
        for n in 2..=4 {
            let raw: HashSet<String> = enumerate(n).iter().map(|v| fold_key(&f(v))).collect();
            let all: HashSet<String> = tuples(n).iter().map(|t| fold_key(t)).collect();
            assert_eq!(raw, all, "n={n}");
        }
    }
}
