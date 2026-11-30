//! Scales as lists of pitches: writing and reading Scala `.scl` files,
//! comparing a found scale with named ones, and counting the dips of the
//! scale strip as chords are stacked.
//!
//! The `.scl` rules were read on 2026-11-30 from
//! huygens-fokker.org/scala/scl_format.html: lines starting with `!` are
//! comments; the first other line is the description and the next the
//! number of pitches; one pitch per line; a value with a period is cents,
//! otherwise a ratio; 1/1 is implicit and not listed; anything after the
//! value is ignored; a negative ratio is an error.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::harmonicity::{Harmonicity, mix_curves};
use crate::roughness::{self, Dip, Timbre};

/// Most pitches read from one file.
pub const MAX_NOTES: usize = 4096;
/// Largest `.scl` file read, in bytes.
pub const MAX_FILE: u64 = 256 * 1024;
/// Most files read from one folder.
pub const MAX_FILES: usize = 20_000;
const OCTAVE: f64 = 1200.0;

/// A scale: its pitches in cents above its first note, rising. The first
/// note (0) is not listed; the last pitch is the period (the octave, for
/// most).
#[derive(Debug, Clone, PartialEq)]
pub struct Scale {
    pub name: String,
    pub cents: Vec<f64>,
}

fn cents_of(ratio: f64) -> f64 {
    OCTAVE * ratio.log2()
}

/// The text of a `.scl` file. `cents` are the pitches above 1/1, the last
/// one the period. `comments` go at the top, one per line.
pub fn write_scl(description: &str, comments: &[String], cents: &[f64]) -> String {
    // One line each: a line break inside would start a new, wrong line.
    let one_line = |text: &str| text.replace(['\r', '\n'], " ");
    let mut out = String::new();
    for comment in comments {
        out.push_str(&format!("! {}\n", one_line(comment)));
    }
    out.push_str(&format!("{}\n {}\n!\n", one_line(description), cents.len()));
    for value in cents {
        // Always with a period, which is what marks a value as cents.
        out.push_str(&format!(" {value:.5}\n"));
    }
    out
}

/// One pitch line as cents. A value with a period is cents; otherwise it
/// is a ratio, `a/b` or a bare whole number.
fn parse_pitch(line: &str) -> Result<f64, String> {
    let token = line.split_whitespace().next().ok_or("empty pitch line")?;
    // The value ends where the characters a value can hold end; the rest
    // of the token, like the rest of the line, is ignored.
    let end = token
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || matches!(c, '.' | '/') || (*i == 0 && matches!(c, '-' | '+'))))
        .map_or(token.len(), |(i, _)| i);
    let value = &token[..end];
    let bad = || format!("{token:?} is not a pitch");
    let cents = if value.contains('.') {
        if value.contains('/') {
            return Err(bad());
        }
        value.parse::<f64>().map_err(|_| bad())?
    } else {
        if value.starts_with('-') {
            return Err(format!("negative ratio {value:?}"));
        }
        let (top, bottom) = value.split_once('/').unwrap_or((value, "1"));
        let top: u64 = top.parse().map_err(|_| bad())?;
        let bottom: u64 = bottom.parse().map_err(|_| bad())?;
        if top == 0 || bottom == 0 {
            return Err(format!("ratio {value:?} has a zero"));
        }
        cents_of(top as f64 / bottom as f64)
    };
    if cents.is_finite() { Ok(cents) } else { Err(bad()) }
}

/// Read the text of a `.scl` file: its description and its pitches in
/// cents above 1/1, in file order.
pub fn parse_scl(text: &str) -> Result<(String, Vec<f64>), String> {
    let mut lines = text.lines().filter(|l| !l.starts_with('!'));
    let description = lines.next().ok_or("no description line")?.trim().to_string();
    let count_line = lines.next().ok_or("no note count")?;
    let count: usize = count_line
        .split_whitespace()
        .next()
        .and_then(|t| t.parse().ok())
        .ok_or_else(|| format!("note count {:?} is not a whole number", count_line.trim()))?;
    if count > MAX_NOTES {
        return Err(format!("{count} notes is more than the {MAX_NOTES} read"));
    }
    let mut cents = Vec::with_capacity(count);
    for _ in 0..count {
        let line = lines.next().ok_or_else(|| format!("{count} pitches promised, {} found", cents.len()))?;
        cents.push(parse_pitch(line)?);
    }
    Ok((description, cents))
}

/// Named scales worked out from ratios and equal divisions.
pub fn builtin() -> Vec<Scale> {
    let equal = |n: u32| -> Vec<f64> { (1..=n).map(|k| OCTAVE * k as f64 / n as f64).collect() };
    let ratios = |list: &[(u32, u32)]| -> Vec<f64> {
        list.iter().map(|(a, b)| cents_of(*a as f64 / *b as f64)).collect()
    };
    let named = |name: &str, cents: Vec<f64>| Scale { name: name.to_string(), cents };
    vec![
        named("12 equal steps", equal(12)),
        named("19 equal steps", equal(19)),
        named("7 equal steps", equal(7)),
        named("5 equal steps", equal(5)),
        named("Just major (5-limit)", ratios(&[(9, 8), (5, 4), (4, 3), (3, 2), (5, 3), (15, 8), (2, 1)])),
        named("Just minor (5-limit)", ratios(&[(9, 8), (6, 5), (4, 3), (3, 2), (8, 5), (9, 5), (2, 1)])),
        named(
            "Pythagorean diatonic",
            ratios(&[(9, 8), (81, 64), (4, 3), (3, 2), (27, 16), (243, 128), (2, 1)]),
        ),
        named(
            "Pythagorean chromatic",
            ratios(&[
                (256, 243),
                (9, 8),
                (32, 27),
                (81, 64),
                (4, 3),
                (729, 512),
                (3, 2),
                (128, 81),
                (27, 16),
                (16, 9),
                (243, 128),
                (2, 1),
            ]),
        ),
        named("Major pentatonic, 12 equal", vec![200.0, 400.0, 700.0, 900.0, 1200.0]),
        named("Major pentatonic, just", ratios(&[(9, 8), (5, 4), (3, 2), (5, 3), (2, 1)])),
        named("Diatonic major, 12 equal", vec![200.0, 400.0, 500.0, 700.0, 900.0, 1100.0, 1200.0]),
        named(
            "Harmonics 8 to 16",
            ratios(&[(9, 8), (10, 8), (11, 8), (12, 8), (13, 8), (14, 8), (15, 8), (2, 1)]),
        ),
        named("Whole tone, 12 equal", vec![200.0, 400.0, 600.0, 800.0, 1000.0, 1200.0]),
    ]
}

/// What `read_folder` found.
#[derive(Debug, Default)]
pub struct Folder {
    pub scales: Vec<Scale>,
    /// Files that could not be read, with the reason.
    pub errors: Vec<(String, String)>,
    /// True when the folder held more files than are read.
    pub truncated: bool,
}

/// Read every `.scl` file directly inside `dir`. A file that is wrong is
/// reported and the rest are still read.
pub fn read_folder(dir: &Path) -> std::io::Result<Folder> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut out = Folder::default();
    for entry in std::fs::read_dir(dir)? {
        // One entry that cannot be listed does not stop the rest.
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let is_scl = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("scl"));
        if is_scl && path.is_file() {
            if paths.len() == MAX_FILES {
                out.truncated = true;
                break;
            }
            paths.push(path);
        }
    }
    paths.sort();
    for path in paths {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let read = || -> Result<Scale, String> {
            let (description, mut cents) = read_scl(&path)?;
            cents.sort_by(f64::total_cmp);
            let label = if description.is_empty() { name.clone() } else { format!("{name}: {description}") };
            Ok(Scale { name: label, cents })
        };
        match read() {
            Ok(scale) => out.scales.push(scale),
            Err(reason) => out.errors.push((name, reason)),
        }
    }
    Ok(out)
}

/// Read one `.scl` file: its description and pitches in cents. Reads at
/// most `MAX_FILE` bytes, whatever the file's size says.
pub fn read_scl(path: &Path) -> Result<(String, Vec<f64>), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(format!("larger than the {MAX_FILE} bytes read"));
    }
    // Scala files are Latin-1, where every byte is one character.
    let text: String = bytes.iter().map(|b| *b as char).collect();
    parse_scl(&text)
}

/// Write `text` as a new file in `dir` (made if missing), named from
/// `stem`. An existing file is never overwritten: a number is added.
pub fn save_new(dir: &Path, stem: &str, text: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    // Letters, digits and dashes only, so the name is safe on any system
    // and cannot leave the folder.
    let mut safe: String = stem
        .chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' => c,
            '#' => 's',
            _ => '-',
        })
        .collect();
    safe.truncate(60);
    let safe = safe.trim_matches('-');
    for number in 1..=9999 {
        let name = if number == 1 { format!("scale-{safe}.scl") } else { format!("scale-{safe}-{number}.scl") };
        let path = dir.join(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(text.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("9999 files with this name already exist"))
}

/// The pitches of a `.scl` file for marked dips (semitones above the held
/// note): rising, in cents, without the first note, ending on the octave,
/// 1200 cents, which is as far as the strip looks. Returns the pitches and
/// whether the octave had to be added.
pub fn scl_pitches(dips_semis: &[f64]) -> (Vec<f64>, bool) {
    let mut cents: Vec<f64> =
        dips_semis.iter().map(|s| s * 100.0).filter(|c| *c > 0.5 && *c < OCTAVE - 0.5).collect();
    cents.sort_by(f64::total_cmp);
    let had_octave = dips_semis.iter().any(|s| (s * 100.0 - OCTAVE).abs() <= 0.5);
    cents.push(OCTAVE);
    (cents, !had_octave)
}

/// The octave of a timbre in cents: where its second overtone sits, 1200
/// for a harmonic timbre. A timbre with one overtone has the plain octave.
pub fn period_cents(t: &Timbre) -> f64 {
    match t.ratios.get(1) {
        // Odd timbres skip the octave; their second overtone, 3, is not one.
        Some(ratio) if (1.5..3.0).contains(ratio) => 1200.0 * ratio.log2(),
        _ => 1200.0,
    }
}

/// The text of a Scala file for the marked dips, with comments saying
/// what produced it.
pub fn scl_text(t: &Timbre, source: &str, marked: &[Dip], blend: f32, cut: f64) -> String {
    let semis: Vec<f64> = marked.iter().map(|d| d.semis).collect();
    let (cents, added) = scl_pitches(&semis);
    let mut comments = vec![
        "Written by Chord Space: dips of the cost curve when one more voice".to_string(),
        "sweeps the octave above middle C against the notes named here.".to_string(),
        format!("notes: {source}"),
        format!("measure: blend {blend} (0 roughness, 1 harmonicity); depth cut {cut}"),
        format!("timbre ratios: {:?}", t.ratios),
        format!("timbre strengths: {:?}", t.amps),
        "1/1 is middle C.".to_string(),
    ];
    if added {
        comments.push("The last pitch (the octave) was added; no marked dip sat there.".to_string());
    }
    let own = period_cents(t);
    if (own - OCTAVE).abs() > 0.5 {
        comments.push(format!(
            "This timbre's own octave is {own:.3} cents. Only 0 to 1200 cents was searched, so the file ends at 1200."
        ));
    }
    write_scl(&format!("Scale found from {source}"), &comments, &cents)
}

/// How well a found set of notes fits one named scale.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub name: String,
    /// Which note of the named scale the found scale's first note is (0 is
    /// the named scale's own first note).
    pub degree: usize,
    /// Where the named scale's own first note sits, in cents above the
    /// found scale's first note.
    pub tonic_cents: f64,
    /// Found notes with a partner in the named scale within the tolerance.
    pub found_matched: usize,
    pub found_total: usize,
    /// Notes of the named scale with a found note within the tolerance.
    pub named_matched: usize,
    pub named_total: usize,
    /// Average distance, in cents, of the matched found notes.
    pub mean_miss: f64,
}

impl Match {
    /// Share of the found notes matched times share of the named scale's
    /// notes found: 1 only when the two are the same set.
    pub fn score(&self) -> f64 {
        if self.found_total == 0 || self.named_total == 0 {
            return 0.0;
        }
        (self.found_matched as f64 / self.found_total as f64)
            * (self.named_matched as f64 / self.named_total as f64)
    }
}

fn circle_gap(a: f64, b: f64) -> f64 {
    let gap = (a - b).rem_euclid(OCTAVE);
    gap.min(OCTAVE - gap)
}

/// Pitch classes: cents folded into one octave, with near-equal ones kept
/// once (0 and 1200 are one note).
fn classes(cents: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for value in cents.filter(|c| c.is_finite()) {
        let folded = value.rem_euclid(OCTAVE);
        if !out.iter().any(|kept| circle_gap(*kept, folded) < 0.5) {
            out.push(folded);
        }
    }
    out.sort_by(f64::total_cmp);
    out
}

/// Compare found notes (cents above the found scale's first note) with a
/// named scale, octaves set aside. `count_start` says whether the found
/// scale's first note, 0, is one of its notes without being listed, as in
/// a `.scl` file; for a list of dips it is not. Every note of the named
/// scale is tried against the found 0 and the best is returned. A scale
/// and its modes are one entry, so major and minor are not told apart.
/// `None` when the named scale does not repeat at the octave, or either
/// side is empty.
pub fn compare(found_cents: &[f64], count_start: bool, scale: &Scale, tolerance: f64) -> Option<Match> {
    let period = scale.cents.iter().copied().fold(f64::NAN, f64::max);
    if !(period - OCTAVE).abs().le(&1.0) {
        return None;
    }
    let found = classes(count_start.then_some(0.0).into_iter().chain(found_cents.iter().copied()));
    let named = classes(std::iter::once(0.0).chain(scale.cents.iter().copied()));
    if named.is_empty() || found.is_empty() {
        return None;
    }
    let mut best: Option<Match> = None;
    for (rotation, start) in named.iter().enumerate() {
        let turned: Vec<f64> = named.iter().map(|n| (n - start).rem_euclid(OCTAVE)).collect();
        let nearest = |x: f64, set: &[f64]| set.iter().map(|y| circle_gap(x, *y)).fold(f64::INFINITY, f64::min);
        let misses: Vec<f64> =
            found.iter().map(|f| nearest(*f, &turned)).filter(|gap| *gap <= tolerance).collect();
        let named_matched = turned.iter().filter(|n| nearest(**n, &found) <= tolerance).count();
        let candidate = Match {
            name: scale.name.clone(),
            degree: rotation,
            tonic_cents: (OCTAVE - start).rem_euclid(OCTAVE),
            found_matched: misses.len(),
            found_total: found.len(),
            named_matched,
            named_total: named.len(),
            mean_miss: if misses.is_empty() { 0.0 } else { misses.iter().sum::<f64>() / misses.len() as f64 },
        };
        let better = best.as_ref().is_none_or(|b| {
            (candidate.score(), -candidate.mean_miss) > (b.score(), -b.mean_miss)
        });
        if better {
            best = Some(candidate);
        }
    }
    best
}

/// The named scales closest to the found notes, best first.
pub fn rank(found_cents: &[f64], count_start: bool, scales: &[Scale], tolerance: f64, top: usize) -> Vec<Match> {
    let mut all: Vec<Match> =
        scales.iter().filter_map(|s| compare(found_cents, count_start, s, tolerance)).collect();
    all.sort_by(|a, b| {
        b.score().total_cmp(&a.score()).then(a.mean_miss.total_cmp(&b.mean_miss)).then(a.name.cmp(&b.name))
    });
    all.truncate(top);
    all
}

/// The dips at least `cut` times as deep as the deepest one.
pub fn marked(dips: &[Dip], cut: f64) -> Vec<Dip> {
    let deepest = dips.iter().map(|d| d.depth).fold(0.0, f64::max);
    dips.iter().copied().filter(|d| d.depth >= cut * deepest && d.depth > 0.0).collect()
}

/// True when a dip sits on one of `notes` (semitones), octaves aside.
pub fn on_a_note(dip: &Dip, notes: &[f64]) -> bool {
    notes.iter().any(|n| {
        let gap = (dip.semis - n).rem_euclid(12.0);
        gap.min(12.0 - gap) < 0.05
    })
}

/// The dips with the top of the octave folded onto the bottom: the strip
/// sweeps from a note to its octave, and the two ends are one note.
pub fn one_octave(dips: &[Dip]) -> Vec<Dip> {
    let has_bottom = dips.iter().any(|d| d.semis < 0.05);
    dips.iter().copied().filter(|d| !(has_bottom && d.semis > 12.0 - 0.05)).collect()
}

/// One stage of a growing stack: the first chord, the first two, and so on.
#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    /// Notes sounding at this stage.
    pub notes: usize,
    /// Dips at least `cut` of this stage's deepest, on this stage's own
    /// scaling: what the strip marks.
    pub relative: usize,
    /// Of those, how many sit on a note already sounding (octaves aside).
    pub relative_on_notes: usize,
    /// Dips at least one fixed amount deep, the same at every stage: `cut`
    /// of the first stage's deepest dip, with every stage on the first
    /// stage's scaling.
    pub fixed: usize,
    pub fixed_on_notes: usize,
}

/// Count the strip's dips as chords are stacked. `stages` are the notes
/// sounding at each stage, in semitones above the held note. The two ends
/// of the octave count as one note. `model` is the harmonicity model for
/// `t` when the caller already has one.
pub fn growing(
    t: &Timbre,
    model: Option<&Harmonicity>,
    stages: &[Vec<f64>],
    blend: f32,
    cut: f64,
    steps: usize,
) -> Vec<Stage> {
    let built = (blend > 0.0 && model.is_none()).then(|| Harmonicity::new(t));
    let model = if blend > 0.0 { model.or(built.as_ref()) } else { None };
    let range = |curve: &[(f64, f64)]| {
        let low = curve.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let high = curve.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        (low, (high - low).max(1e-12))
    };
    let w = blend.clamp(0.0, 1.0) as f64;
    let mut first: Option<((f64, f64), (f64, f64), f64)> = None;
    let mut out = Vec::new();
    for notes in stages.iter().filter(|n| !n.is_empty()) {
        let rough = roughness::probe(t, notes, steps);
        let harmonic = model.map(|m| m.probe(notes, steps)).unwrap_or_default();
        let own = one_octave(&marked(&roughness::dips(&mix_curves(&rough, &harmonic, blend)), cut));
        // The same mix on the first stage's scaling, so depths at different
        // stages are in one unit.
        let (rough_scale, harm_scale, _) =
            *first.get_or_insert_with(|| (range(&rough), range(&harmonic), 0.0));
        let fixed_curve: Vec<(f64, f64)> = rough
            .iter()
            .enumerate()
            .map(|(i, (semis, r))| {
                let r_share = (r - rough_scale.0) / rough_scale.1;
                let cost = match harmonic.get(i) {
                    Some((_, h)) => (1.0 - w) * r_share + w * (1.0 - (h - harm_scale.0) / harm_scale.1),
                    None => r_share,
                };
                (*semis, cost)
            })
            .collect();
        let fixed_dips = roughness::dips(&fixed_curve);
        if let Some(scaling) = first.as_mut() {
            if out.is_empty() {
                scaling.2 = cut * fixed_dips.iter().map(|d| d.depth).fold(0.0, f64::max);
            }
        }
        let threshold = first.map_or(0.0, |f| f.2);
        let fixed: Vec<Dip> =
            fixed_dips.iter().copied().filter(|d| d.depth >= threshold && d.depth > 0.0).collect();
        let fixed = one_octave(&fixed);
        out.push(Stage {
            notes: notes.len(),
            relative: own.len(),
            relative_on_notes: own.iter().filter(|d| on_a_note(d, notes)).count(),
            fixed: fixed.len(),
            fixed_on_notes: fixed.iter().filter(|d| on_a_note(d, notes)).count(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn a_written_file_reads_back() {
        let cents = [203.91, 386.31371, 701.955, 1200.0];
        let text = write_scl("Found scale", &["chords: C F G".into(), "two\nlines".into()], &cents);
        assert!(text.contains("! two lines\n"));
        let (description, read) = parse_scl(&text).unwrap();
        assert_eq!(description, "Found scale");
        assert_eq!(read.len(), 4);
        for (a, b) in cents.iter().zip(&read) {
            assert!(close(*a, *b));
        }
        // No pitches at all is a legal file.
        assert_eq!(parse_scl(&write_scl("", &[], &[])).unwrap(), (String::new(), vec![]));
    }

    #[test]
    fn the_format_rules_are_followed() {
        let text = "! meanquar.scl\n!\nA description\n 6\n!\n 76.04900\n 5/4 E\\\n 408.\n 100.0 cents\n 2\n -5.0\n";
        let (description, cents) = parse_scl(text).unwrap();
        assert_eq!(description, "A description");
        assert!(close(cents[0], 76.049));
        assert!(close(cents[1], 386.3137)); // a ratio, with text after it
        assert!(close(cents[2], 408.0)); // a period makes it cents
        assert!(close(cents[3], 100.0));
        assert!(close(cents[4], 1200.0)); // a bare whole number is a ratio
        assert!(close(cents[5], -5.0)); // negative cents are allowed
        // An unreduced ratio is fine; lines after the count are ignored.
        assert!(close(parse_scl("x\n1\n10/20\njunk\n").unwrap().1[0], -1200.0));
        // An empty description is an empty line.
        assert_eq!(parse_scl("\n0\n").unwrap().0, "");
        // CRLF line ends, as the archive's files have.
        assert_eq!(parse_scl("d\r\n 1\r\n 3/2\r\n").unwrap().1.len(), 1);
    }

    #[test]
    fn wrong_files_are_refused() {
        for text in [
            "",
            "only a description\n",
            "d\nmany\n",
            "d\n2\n3/2\n",
            "d\n1\n-3/2\n",
            "d\n1\n3/0\n",
            "d\n1\n0/3\n",
            "d\n1\nfifth\n",
            "d\n1\n3/2/1\n",
            "d\n1\n1.5/2\n",
            "d\n99999999\n",
            "d\n-1\n",
        ] {
            assert!(parse_scl(text).is_err(), "accepted {text:?}");
        }
        // Too large to be a number.
        assert!(parse_scl(&format!("d\n1\n{}.\n", "9".repeat(400))).is_err());
    }

    #[test]
    fn twelve_equal_matches_itself_from_any_note() {
        let twelve = &builtin()[0];
        let shifted: Vec<f64> = (0..12).map(|k| 300.0 + 100.0 * k as f64).collect();
        let m = compare(&shifted, false, twelve, 15.0).unwrap();
        assert_eq!((m.found_matched, m.found_total, m.named_matched, m.named_total), (12, 12, 12, 12));
        assert!(m.mean_miss < 1e-9);
        assert_eq!(m.score(), 1.0);
    }

    #[test]
    fn just_major_against_twelve_equal_has_the_known_misses() {
        let all = builtin();
        let just = all.iter().find(|s| s.name.starts_with("Just major")).unwrap();
        let twelve = &all[0];
        // Every just note is within 16 cents of an equal one, the third
        // 13.7 flat and the sixth and seventh further.
        let m = compare(&just.cents, true, twelve, 16.0).unwrap();
        assert_eq!((m.found_matched, m.found_total), (7, 7));
        assert_eq!((m.named_matched, m.named_total), (7, 12));
        // 0, 3.9, 13.7, 2.0, 2.0, 15.6, 11.7 over seven notes.
        assert!((m.mean_miss - 6.98).abs() < 0.05, "mean miss {}", m.mean_miss);
        // Tighter than the third's miss, the third, sixth and seventh drop out.
        let tight = compare(&just.cents, true, twelve, 10.0).unwrap();
        assert_eq!(tight.found_matched, 4);
    }

    #[test]
    fn a_scale_is_found_whatever_note_it_starts_on() {
        let all = builtin();
        let just = all.iter().find(|s| s.name.starts_with("Just major")).unwrap();
        // The same scale named from its fifth.
        let fifth = 701.955;
        let turned: Vec<f64> = just.cents.iter().map(|c| (c - fifth).rem_euclid(1200.0)).collect();
        let ranked = rank(&turned, true, &all, 5.0, 3);
        assert!(ranked[0].name.starts_with("Just major"));
        assert_eq!(ranked[0].score(), 1.0);
        // The found scale starts on the named scale's fifth, so the named
        // scale's own first note is a fourth above the found start.
        assert_eq!(ranked[0].degree, 4);
        assert!(close(ranked[0].tonic_cents, 1200.0 - fifth));
        // Without its start counted, a list that leaves 0 out is one note short.
        let listed: Vec<f64> = turned.iter().copied().filter(|c| *c > 1.0 && *c < 1199.0).collect();
        assert_eq!(compare(&listed, false, just, 5.0).unwrap().found_total, 6);
        assert_eq!(compare(&listed, true, just, 5.0).unwrap().found_total, 7);
        // A scale that does not repeat at the octave is left out.
        let odd = Scale { name: "BP".into(), cents: vec![146.3, 1901.955] };
        assert!(compare(&turned, true, &odd, 15.0).is_none());
        assert!(compare(&[], true, &Scale { name: "empty".into(), cents: vec![] }, 15.0).is_none());
        assert!(compare(&[], false, just, 15.0).is_none());
    }

    #[test]
    fn the_file_ends_on_the_period() {
        let (cents, added) = scl_pitches(&[0.0, 7.02, 3.86, 12.0]);
        assert_eq!(cents.len(), 3);
        assert!(close(cents[0], 386.0) && close(cents[1], 702.0) && close(cents[2], 1200.0));
        assert!(!added);
        let (cents, added) = scl_pitches(&[7.02]);
        assert!(added && close(*cents.last().unwrap(), 1200.0));
        // A stretched timbre's file still ends at 1200, and says why.
        let stretched = Timbre::stretched(7, 0.88, 2.1);
        let dip = Dip { semis: 11.5, value: 0.0, depth: 1.0 };
        let text = scl_text(&stretched, "C", &[dip], 0.0, 0.15);
        let (_, read) = parse_scl(&text).unwrap();
        assert!(close(read[0], 1150.0) && close(read[1], 1200.0));
        assert!(text.contains("own octave is 1284."));
        assert!(!scl_text(&Timbre::harmonic(7, 0.88), "C", &[dip], 0.0, 0.15).contains("own octave"));
    }

    #[test]
    fn a_folder_is_read_past_a_damaged_file() {
        let dir = std::env::temp_dir().join(format!("chord-math-scale-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("good.scl"), "Fifth and octave\n2\n2/1\n3/2\n").unwrap();
        std::fs::write(dir.join("bad.SCL"), "broken\nnot a count\n").unwrap();
        std::fs::write(dir.join("latin.scl"), b"caf\xe9\n1\n2/1\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "ignored").unwrap();
        let folder = read_folder(&dir).unwrap();
        assert_eq!(folder.scales.len(), 2);
        assert_eq!(folder.errors.len(), 1);
        assert_eq!(folder.errors[0].0, "bad.SCL");
        let good = folder.scales.iter().find(|s| s.name.starts_with("good.scl")).unwrap();
        assert!(close(good.cents[0], 701.955) && close(good.cents[1], 1200.0)); // sorted
        assert!(folder.scales.iter().any(|s| s.name.contains("caf\u{e9}")));

        // Saving never overwrites, and a name cannot leave the folder.
        let first = save_new(&dir, "..\\..\\C F# G", "a").unwrap();
        let second = save_new(&dir, "..\\..\\C F# G", "b").unwrap();
        assert_ne!(first, second);
        assert_eq!(first.parent().unwrap(), dir);
        assert_eq!(first.file_name().unwrap().to_string_lossy(), "scale-C-Fs-G.scl");
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "a");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(read_folder(&dir).is_err());
    }

    #[test]
    fn stages_are_counted_on_one_scale() {
        let t = Timbre::harmonic(7, 0.88);
        let stages = vec![vec![0.0, 4.0, 7.0], vec![0.0, 4.0, 5.0, 7.0, 9.0, 12.0]];
        let out = growing(&t, None, &stages, 0.0, 0.25, 2400);
        assert_eq!(out.len(), 2);
        assert_eq!((out[0].notes, out[1].notes), (3, 6));
        // The first stage is its own yardstick, so its two counts agree.
        assert_eq!(out[0].relative, out[0].fixed);
        // The strip's own rule gives the same count as `marked` on the curve.
        let curve = mix_curves(&roughness::probe(&t, &stages[1], 2400), &[], 0.0);
        let all = marked(&roughness::dips(&curve), 0.25);
        // C is sounding, so both ends of the octave are dips and count once.
        assert!(all.first().unwrap().semis < 0.05 && all.last().unwrap().semis > 11.95);
        assert_eq!(out[1].relative, all.len() - 1);
        assert_eq!(one_octave(&all).len(), all.len() - 1);
        // A top end with no bottom end is kept.
        assert_eq!(one_octave(&all[1..]).len(), all.len() - 1);
        assert!(out.iter().all(|s| s.relative_on_notes <= s.relative && s.fixed_on_notes <= s.fixed));
        assert!(out[0].relative_on_notes >= 3);
        // With harmonicity mixed in it still runs and counts.
        let mixed = growing(&t, None, &stages, 0.5, 0.25, 600);
        assert!(mixed.iter().all(|s| s.relative > 0));
        // A model handed in gives the same counts as one built inside.
        let model = Harmonicity::new(&t);
        assert_eq!(mixed, growing(&t, Some(&model), &stages, 0.5, 0.25, 600));
        assert!(growing(&t, None, &[vec![]], 0.0, 0.25, 600).is_empty());
    }
}
