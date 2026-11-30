//! The scorer behind the `chord-score` command: tone sets in, roughness
//! and harmonicity out, as JSON lines. All the maths is `chord-math`'s;
//! this crate only reads, converts units and writes.

use std::io::{BufRead, Read, Write};
use std::path::Path;

use chord_math::harmonicity::{self, Harmonicity, mix_curves, mixed_wells};
use chord_math::roughness::{self, Dip, Timbre};
pub use chord_math::scale::{period_cents, scl_text};
use chord_math::scale::{self, Scale};
use chord_math::theory;
use serde::Deserialize;
use serde_json::{Value, json};

/// Most pitches accepted in one set. Roughness grows with the square of
/// the count, so this bounds the work one input line can ask for.
pub const MAX_PITCHES: usize = 64;
/// Longest input line read, in bytes.
pub const MAX_LINE: usize = 1 << 20;

/// The held pitch of `chord-math` (middle C), which every unit is turned
/// into semitones above.
fn held_hz() -> f64 {
    roughness::hz(0.0)
}

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    /// Semitones above `ref_hz`.
    #[default]
    Semitones,
    /// Cents above `ref_hz`.
    Cents,
    /// Octaves above `ref_hz` (log2 of the frequency ratio).
    Octaves,
    /// MIDI note numbers, 60 = middle C; `ref_hz` is ignored.
    Midi,
    /// Frequencies in hertz; `ref_hz` is ignored.
    Hz,
}

/// One input line.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetIn {
    /// Anything; written back unchanged.
    #[serde(default)]
    pub id: Value,
    pub pitches: Vec<f64>,
    #[serde(default)]
    pub unit: Unit,
    /// The pitch that 0 means, for the relative units. Middle C if absent.
    #[serde(default)]
    pub ref_hz: Option<f64>,
}

/// Pitches in any unit as semitones above middle C.
pub fn to_semis(set: &SetIn) -> Result<Vec<f64>, String> {
    if set.pitches.is_empty() {
        return Err("no pitches".into());
    }
    if set.pitches.len() > MAX_PITCHES {
        return Err(format!("more than {MAX_PITCHES} pitches"));
    }
    let relative = matches!(set.unit, Unit::Semitones | Unit::Cents | Unit::Octaves);
    let reference = match set.ref_hz {
        Some(hz) if relative && hz.is_finite() && hz > 0.0 => 12.0 * (hz / held_hz()).log2(),
        Some(_) if relative => return Err("ref_hz must be a positive number".into()),
        _ => 0.0,
    };
    set.pitches
        .iter()
        .map(|&p| {
            if !p.is_finite() {
                return Err("pitches must be finite numbers".to_string());
            }
            let semis = match set.unit {
                Unit::Semitones => p + reference,
                Unit::Cents => p / 100.0 + reference,
                Unit::Octaves => 12.0 * p + reference,
                Unit::Midi => p - roughness::HELD_MIDI,
                Unit::Hz if p > 0.0 => 12.0 * (p / held_hz()).log2(),
                Unit::Hz => return Err("hz pitches must be positive".to_string()),
            };
            // Ten octaves either side of middle C: far past hearing, and it
            // keeps frequencies finite.
            if semis.abs() > 120.0 {
                return Err("pitch is more than ten octaves from middle C".to_string());
            }
            Ok(semis)
        })
        .collect()
}

/// A timbre from command-line choices. `amps`, when given, sets both the
/// overtone count and their strengths.
pub fn timbre(kind: &str, partials: usize, rolloff: f64, octave: f64, amps: Option<&[f64]>) -> Result<Timbre, String> {
    if let Some(amps) = amps {
        if amps.is_empty() || amps.len() > 32 || amps.iter().any(|a| !a.is_finite() || *a < 0.0) {
            return Err("--amps needs 1 to 32 numbers, none negative".into());
        }
        if amps.iter().all(|a| *a == 0.0) {
            return Err("--amps are all zero".into());
        }
    }
    if kind == "published" {
        // Fixed by the publication; the other choices do not apply.
        return match amps {
            Some(_) => Err("--amps cannot be combined with the published timbre".into()),
            None => Ok(harmonicity::published_timbre()),
        };
    }
    let count = amps.map_or(partials, <[f64]>::len);
    if !(1..=32).contains(&count) {
        return Err("--partials must be 1 to 32".into());
    }
    if !(rolloff.is_finite() && rolloff > 0.0 && rolloff <= 1.0) {
        return Err("--rolloff must be above 0 and at most 1".into());
    }
    let mut t = match kind {
        "harmonic" => Timbre::harmonic(count, rolloff),
        "odd" => Timbre::odd(count, rolloff),
        "stretched" => {
            if !(octave.is_finite() && (1.5..=3.0).contains(&octave)) {
                return Err("--octave must be 1.5 to 3".into());
            }
            Timbre::stretched(count, rolloff, octave)
        }
        other => return Err(format!("unknown timbre {other:?}")),
    };
    if let Some(amps) = amps {
        t.amps = amps.to_vec();
    }
    Ok(t)
}

/// Scores sets with one timbre. Built once; the harmonicity table is the
/// costly part.
pub struct Scorer {
    pub timbre: Timbre,
    model: Harmonicity,
    pub positions: usize,
}

impl Scorer {
    /// `positions` is how many places round the circle the template is
    /// tried at, 12 to 4800.
    pub fn new(timbre: Timbre, positions: usize) -> Result<Self, String> {
        if !(12..=4800).contains(&positions) {
            return Err("--positions must be 12 to 4800".into());
        }
        let model = Harmonicity::new(&timbre);
        Ok(Scorer { timbre, model, positions })
    }

    /// (roughness, harmonicity) of pitches in semitones above middle C.
    pub fn score(&self, semis: &[f64]) -> (f64, f64) {
        (roughness::chord(&self.timbre, semis), self.model.value(semis, self.positions))
    }

    /// The first output line: what produced the numbers that follow.
    pub fn header(&self) -> Value {
        json!({
            "tool": "chord-score",
            "version": env!("CARGO_PKG_VERSION"),
            "timbre": { "ratios": self.timbre.ratios, "amps": self.timbre.amps },
            "held_hz": held_hz(),
            "roughness": "Sethares' fit to Plomp and Levelt, summed over pairs of overtones; depends on register",
            "harmonicity": "Harrison and Pearce's method on this timbre, exact overtone places, in bits; ignores register",
            "harmonicity_positions": self.positions,
            "blur_cents": harmonicity::BLUR_CENTS,
        })
    }

    /// One output line for one input line. Never fails: a bad line gives
    /// an `error` field.
    pub fn line(&self, number: usize, text: &str) -> Value {
        let set: SetIn = match serde_json::from_str(text) {
            Ok(set) => set,
            Err(e) => return json!({ "line": number, "error": format!("not a tone set: {e}") }),
        };
        match to_semis(&set) {
            Err(e) => json!({ "line": number, "id": set.id, "error": e }),
            Ok(semis) => {
                let (rough, harmonic) = self.score(&semis);
                json!({
                    "line": number,
                    "id": set.id,
                    "voices": semis.len(),
                    "roughness": rough,
                    "harmonicity": harmonic,
                })
            }
        }
    }

    /// Score every non-blank line of `input`, writing the header and then
    /// one line per input line. Returns how many lines had errors.
    pub fn run(&self, input: impl BufRead, mut out: impl Write) -> std::io::Result<usize> {
        writeln!(out, "{}", self.header())?;
        let mut errors = 0;
        let mut input = input;
        let mut buffer = Vec::new();
        let mut number = 0;
        loop {
            buffer.clear();
            // Read at most one byte past the cap so an endless line cannot
            // fill memory.
            let read = Read::take(&mut input, MAX_LINE as u64 + 1).read_until(b'\n', &mut buffer)?;
            if read == 0 {
                break;
            }
            number += 1;
            let result = if buffer.len() > MAX_LINE && buffer.last() != Some(&b'\n') {
                // Skip the rest of the oversized line.
                let mut rest = Vec::new();
                loop {
                    rest.clear();
                    let more = Read::take(&mut input, MAX_LINE as u64).read_until(b'\n', &mut rest)?;
                    if more == 0 || rest.last() == Some(&b'\n') {
                        break;
                    }
                }
                json!({ "line": number, "error": "line too long" })
            } else {
                // A byte-order mark, which PowerShell redirection adds, is
                // not part of the first line.
                match std::str::from_utf8(&buffer).map(|t| t.trim_start_matches('\u{feff}').trim()) {
                    Ok("") => continue,
                    Ok(text) => self.line(number, text),
                    Err(_) => json!({ "line": number, "error": "line is not UTF-8" }),
                }
            };
            errors += usize::from(result.get("error").is_some());
            writeln!(out, "{result}")?;
        }
        Ok(errors)
    }
}

/// The wells of the mixed field for `voices` voices (2 to 4), lowest
/// first, as the viewer finds them. `limit` caps how many are returned.
pub fn wells(t: &Timbre, voices: usize, step: f64, blend: f32, limit: usize) -> Result<Value, String> {
    if !(2..=4).contains(&voices) {
        return Err("--voices must be 2, 3 or 4".into());
    }
    let floor = match voices {
        2 => 0.005,
        3 => 0.05,
        _ => 0.125,
    };
    if !(step.is_finite() && step >= floor && step <= 1.0) {
        return Err(format!("--step must be {floor} to 1 for {voices} voices"));
    }
    if !(0.0..=1.0).contains(&blend) {
        return Err("--blend must be 0 to 1".into());
    }
    if limit == 0 {
        return Err("--limit must be at least 1".into());
    }
    let rough = roughness::field(t, voices, step);
    let model = Harmonicity::new(t);
    let harmonic = model.field(voices, step);
    let (field, found) = mixed_wells(t, &rough, &harmonic, &model, blend, limit);
    let list: Vec<Value> = found
        .iter()
        .take(limit)
        .map(|w| {
            let all: Vec<f64> = std::iter::once(0.0).chain(w.semis.iter().copied()).collect();
            json!({
                "semitones": all,
                "cost": w.value,
                "roughness": roughness::chord(t, &all),
                "harmonicity": model.field_value(&w.semis),
                "doubling": w.doubling,
            })
        })
        .collect();
    Ok(json!({
        "voices": voices,
        "step": field.step,
        "blend": blend,
        "timbre": { "ratios": t.ratios, "amps": t.amps },
        "note": "semitones above the held voice (middle C); cost is each measure's share of its own range, mixed",
        "harmonicity_positions": harmonicity::FIELD_POSITIONS,
        "wells_found": found.len(),
        "wells": list,
    }))
}

/// The dips of the scale strip for `notes` (semitones above middle C)
/// sounding together while one more voice sweeps the octave.
pub fn dips(t: &Timbre, notes: &[f64], blend: f32, steps: usize) -> Result<Value, String> {
    if notes.is_empty() || notes.len() > MAX_PITCHES {
        return Err(format!("--notes needs 1 to {MAX_PITCHES} pitches"));
    }
    if notes.iter().any(|n| !n.is_finite() || n.abs() > 120.0) {
        return Err("--notes must be finite and within ten octaves of middle C".into());
    }
    if !(0.0..=1.0).contains(&blend) {
        return Err("--blend must be 0 to 1".into());
    }
    let steps = steps.clamp(12, 12_000);
    let rough = roughness::probe(t, notes, steps);
    let harmonic = if blend > 0.0 { Harmonicity::new(t).probe(notes, steps) } else { Vec::new() };
    let curve = mix_curves(&rough, &harmonic, blend);
    let found = roughness::dips(&curve);
    let deepest = found.iter().map(|d| d.depth).fold(0.0, f64::max);
    let list: Vec<Value> = found
        .iter()
        .map(|d| {
            let (p, q, offset) = roughness::nearest_ratio(d.semis);
            json!({
                "semitones": d.semis,
                "cost": d.value,
                "depth": d.depth,
                "depth_share": if deepest > 0.0 { d.depth / deepest } else { 0.0 },
                "nearest_ratio": format!("{p}:{q}"),
                "ratio_offset_semitones": offset,
            })
        })
        .collect();
    Ok(json!({
        "notes": notes,
        "blend": blend,
        "steps": steps,
        "timbre": { "ratios": t.ratios, "amps": t.amps },
        "dips": list,
    }))
}

/// The notes sounding after each chord of `text` ("C F G" or bracketed
/// note lists), in semitones above middle C: the first chord, the first
/// two, and so on.
pub fn chord_stages(text: &str) -> Result<Vec<Vec<f64>>, String> {
    let parsed = theory::parse_progression_any(text);
    if let Some(error) = parsed.errors.first() {
        return Err(error.clone());
    }
    if parsed.chords.is_empty() {
        return Err("--chords has no chords".into());
    }
    if parsed.chords.len() > 32 {
        return Err("--chords takes at most 32 chords".into());
    }
    Ok((1..=parsed.chords.len()).map(|k| roughness::stack(&parsed.chords[..k])).collect())
}

fn check_strip(notes: &[f64], blend: f32, cut: f64) -> Result<(), String> {
    if notes.is_empty() || notes.len() > MAX_PITCHES {
        return Err(format!("1 to {MAX_PITCHES} notes are needed (--notes or --chords)"));
    }
    if notes.iter().any(|n| !n.is_finite() || n.abs() > 120.0) {
        return Err("notes must be finite and within ten octaves of middle C".into());
    }
    if !(0.0..=1.0).contains(&blend) {
        return Err("--blend must be 0 to 1".into());
    }
    if !(0.0..=1.0).contains(&cut) {
        return Err("--cut must be 0 to 1".into());
    }
    Ok(())
}

/// The strip's marked dips for `notes`: those at least `cut` of the deepest.
pub fn marked_dips(t: &Timbre, notes: &[f64], blend: f32, cut: f64, steps: usize) -> Result<Vec<Dip>, String> {
    check_strip(notes, blend, cut)?;
    let steps = steps.clamp(12, 12_000);
    let rough = roughness::probe(t, notes, steps);
    let harmonic = if blend > 0.0 { Harmonicity::new(t).probe(notes, steps) } else { Vec::new() };
    Ok(scale::marked(&roughness::dips(&mix_curves(&rough, &harmonic, blend)), cut))
}

/// Most notes a found scale may have when compared; the work grows with
/// the square of it for every named scale.
pub const MAX_FOUND: usize = 512;

/// The named scales closest to `found_cents` (cents above the found
/// scale's first note). `count_start` is true when that first note is a
/// note of the scale without being listed, as in a `.scl` file. `sounding`
/// are the notes that were sounding (semitones) when the scale was found,
/// if it came from the strip. The built-in list, plus every `.scl` file in
/// `folder` when one is given.
pub fn compare(
    found_cents: &[f64],
    count_start: bool,
    sounding: Option<&[f64]>,
    folder: Option<&Path>,
    tolerance: f64,
    top: usize,
) -> Result<Value, String> {
    if !(tolerance.is_finite() && tolerance > 0.0 && tolerance <= 100.0) {
        return Err("--tolerance must be above 0 and at most 100 cents".into());
    }
    if top == 0 {
        return Err("--top must be at least 1".into());
    }
    if found_cents.len() > MAX_FOUND || found_cents.iter().any(|c| !c.is_finite()) {
        return Err(format!("the found scale has more than {MAX_FOUND} notes or a value that is not a number"));
    }
    if count_start && found_cents.iter().copied().fold(0.0, f64::max) > 1201.0 {
        return Err("the found scale goes past the octave; only scales that repeat at the octave are compared".into());
    }
    let mut scales: Vec<Scale> = scale::builtin();
    let built_in = scales.len();
    let mut unreadable = Vec::new();
    let mut truncated = false;
    if let Some(dir) = folder {
        let read = scale::read_folder(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        scales.extend(read.scales);
        unreadable = read.errors;
        truncated = read.truncated;
    }
    let ranked = scale::rank(found_cents, count_start, &scales, tolerance, usize::MAX);
    let not_octave = scales.len() - ranked.len();
    // How many of the found notes were sounding already: those are dips by
    // construction, so a match made of them says little.
    let already = sounding.map(|notes| {
        found_cents
            .iter()
            .filter(|c| scale::on_a_note(&Dip { semis: **c / 100.0, value: 0.0, depth: 0.0 }, notes))
            .count()
    });
    let list: Vec<Value> = ranked
        .iter()
        .take(top)
        .map(|m| {
            json!({
                "name": m.name,
                "score": m.score(),
                "found_matched": m.found_matched,
                "found_total": m.found_total,
                "named_matched": m.named_matched,
                "named_total": m.named_total,
                "mean_miss_cents": m.mean_miss,
                "found_start_is_its_degree": m.degree,
                "its_first_note_at_cents": m.tonic_cents,
            })
        })
        .collect();
    Ok(json!({
        "found_cents": found_cents,
        "tolerance_cents": tolerance,
        "note": "octaves set aside; every note of a named scale is tried against the found scale's first note, so a scale and its modes are one entry (major and minor are not told apart); score is the share of found notes matched times the share of the named scale found; its_first_note_at_cents is where the named scale's own first note sits above the found scale's first note",
        "found_notes_already_sounding": already,
        "caution": "a note already sounding is always a dip, so a found scale made only of sounding notes matches whatever scale those notes spell",
        "scales_built_in": built_in,
        "scales_from_folder": scales.len() - built_in,
        "scales_left_out_not_octave_or_empty": not_octave,
        "files_unreadable": unreadable.iter().map(|(f, why)| json!({"file": f, "why": why})).collect::<Vec<_>>(),
        "folder_truncated": truncated,
        "matches": list,
    }))
}

/// The dip counts as chords are stacked, see `scale::growing`.
pub fn growing(t: &Timbre, stages: &[Vec<f64>], blend: f32, cut: f64, steps: usize) -> Result<Value, String> {
    for notes in stages {
        check_strip(notes, blend, cut)?;
    }
    let steps = steps.clamp(12, 12_000);
    let rows: Vec<Value> = scale::growing(t, None, stages, blend, cut, steps)
        .iter()
        .enumerate()
        .map(|(i, s)| {
            json!({
                "chords": i + 1,
                "notes_sounding": s.notes,
                "dips_marked": s.relative,
                "dips_marked_on_sounding_notes": s.relative_on_notes,
                "dips_fixed_depth": s.fixed,
                "dips_fixed_depth_on_sounding_notes": s.fixed_on_notes,
            })
        })
        .collect();
    Ok(json!({
        "blend": blend,
        "cut": cut,
        "steps": steps,
        "timbre": { "ratios": t.ratios, "amps": t.amps },
        "note": "dips_marked: at least `cut` of that stage's deepest dip, on that stage's own scaling (what the strip marks). dips_fixed_depth: at least `cut` of the first stage's deepest dip, every stage on the first stage's scaling. The two ends of the octave count as one note. The ends of the sweep can be dips only because the sweep stops there.",
        "stages": rows,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 5*exp(-3.51*s*d) - 5*exp(-5.75*s*d), s = 0.24/(0.0207*f1 + 18.96),
    /// f1 = 261.6255653, d = f1*(2^(1/12) - 1).
    const HAND_ROUGHNESS: f64 = 0.8482636201279243;

    fn scorer() -> Scorer {
        Scorer::new(Timbre::harmonic(7, 0.88), harmonicity::POSITIONS).unwrap()
    }

    #[test]
    fn numbers_are_chord_maths() {
        // The published harmonicity values, with the published spectrum.
        let published = Scorer::new(harmonicity::published_timbre(), harmonicity::POSITIONS).unwrap();
        let major = published.line(1, r#"{"pitches":[60,64,67],"unit":"midi"}"#);
        assert!((major["harmonicity"].as_f64().unwrap() - 0.94148).abs() < 1e-3);
        let dim = published.line(2, r#"{"pitches":[60,63,66],"unit":"midi"}"#);
        assert!((dim["harmonicity"].as_f64().unwrap() - 0.72519).abs() < 1e-3);
        // Roughness is the library's, to the last digit.
        let s = scorer();
        let out = s.line(3, r#"{"pitches":[0,4,7]}"#);
        assert_eq!(out["roughness"].as_f64().unwrap(), roughness::chord(&s.timbre, &[0.0, 4.0, 7.0]));
        assert_eq!(out["voices"], 3);
        // And a value worked outside this program (Python, from Sethares'
        // formula): two pure tones a semitone apart at middle C.
        let sine = Scorer::new(Timbre::harmonic(1, 1.0), harmonicity::POSITIONS).unwrap();
        let pair = sine.line(4, r#"{"pitches":[0,1]}"#);
        assert!((pair["roughness"].as_f64().unwrap() - HAND_ROUGHNESS).abs() < 1e-9);
    }

    #[test]
    fn every_unit_gives_the_same_chord() {
        let s = scorer();
        let c = held_hz();
        let lines = [
            r#"{"pitches":[0,4,7]}"#.to_string(),
            r#"{"pitches":[0,400,700],"unit":"cents"}"#.to_string(),
            r#"{"pitches":[60,64,67],"unit":"midi"}"#.to_string(),
            format!(r#"{{"pitches":[0,{},{}],"unit":"octaves"}}"#, 4.0 / 12.0, 7.0 / 12.0),
            format!(
                r#"{{"pitches":[{},{},{}],"unit":"hz"}}"#,
                c,
                c * 2f64.powf(4.0 / 12.0),
                c * 2f64.powf(7.0 / 12.0)
            ),
            // The same chord a fifth lower, named from a reference a fifth lower.
            format!(r#"{{"pitches":[7,11,14],"ref_hz":{}}}"#, c * 2f64.powf(-7.0 / 12.0)),
        ];
        let first = s.line(1, &lines[0]);
        for text in &lines[1..] {
            let out = s.line(1, text);
            for key in ["roughness", "harmonicity"] {
                let (a, b) = (first[key].as_f64().unwrap(), out[key].as_f64().unwrap());
                assert!((a - b).abs() < 1e-9, "{key} differs for {text}: {a} against {b}");
            }
        }
    }

    #[test]
    fn a_reference_moves_roughness_but_not_harmonicity() {
        let s = scorer();
        let high = s.line(1, r#"{"pitches":[0,4,7],"ref_hz":600}"#);
        let low = s.line(1, r#"{"pitches":[0,4,7],"ref_hz":150}"#);
        assert!((high["harmonicity"].as_f64().unwrap() - low["harmonicity"].as_f64().unwrap()).abs() < 1e-9);
        assert!(low["roughness"].as_f64().unwrap() > high["roughness"].as_f64().unwrap());
    }

    #[test]
    fn bad_input_is_an_error_line_not_a_crash() {
        let s = scorer();
        let bad = [
            "not json",
            "{}",
            r#"{"pitches":[]}"#,
            r#"{"pitches":["a"]}"#,
            r#"{"pitches":[1e999]}"#,
            r#"{"pitches":[0,-5],"unit":"hz"}"#,
            r#"{"pitches":[0],"unit":"furlongs"}"#,
            r#"{"pitches":[0],"ref_hz":0}"#,
            r#"{"pitches":[0],"ref_hz":-3}"#,
            r#"{"pitches":[0],"unit":"cents","ref_hz":0}"#,
            r#"{"pitches":[5000]}"#,
            r#"{"pitches":[0],"extra":1}"#,
            r#"[0,4,7]"#,
        ];
        for text in bad {
            let out = s.line(9, text);
            assert!(out["error"].is_string(), "no error for {text}: {out}");
            assert_eq!(out["line"], 9);
        }
        // A reference is not looked at by the units that do not use it.
        assert!(s.line(1, r#"{"pitches":[440],"unit":"hz","ref_hz":0}"#)["error"].is_null());
        let many = format!(r#"{{"pitches":[{}]}}"#, vec!["0"; MAX_PITCHES + 1].join(","));
        assert!(s.line(1, &many)["error"].is_string());
    }

    #[test]
    fn a_run_writes_a_header_then_one_line_each() {
        let s = scorer();
        // Starts with a byte-order mark, as a file written by PowerShell does.
        let input = "\u{feff}{\"id\":\"a\",\"pitches\":[0,7]}\n\nrubbish\n{\"id\":{\"x\":1},\"pitches\":[0]}";
        let mut out = Vec::new();
        let errors = s.run(input.as_bytes(), &mut out).unwrap();
        assert_eq!(errors, 1);
        let lines: Vec<Value> =
            String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0]["tool"], "chord-score");
        assert_eq!(lines[0]["timbre"]["amps"].as_array().unwrap().len(), 7);
        assert_eq!(lines[1]["id"], "a");
        assert_eq!(lines[1]["line"], 1);
        // The blank line is skipped but still counted, so numbers match the file.
        assert_eq!(lines[2]["line"], 3);
        assert!(lines[2]["error"].is_string());
        assert_eq!(lines[3]["id"]["x"], 1);
        assert!(lines[3]["harmonicity"].as_f64().unwrap().is_finite());
    }

    #[test]
    fn an_oversized_line_is_refused_and_the_next_still_scored() {
        let s = scorer();
        let mut input = vec![b' '; MAX_LINE + 10];
        input.extend_from_slice(b"\n{\"pitches\":[0,7]}\n");
        let mut out = Vec::new();
        assert_eq!(s.run(&input[..], &mut out).unwrap(), 1);
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[1].contains("line too long"));
        assert!(lines[2].contains("roughness"));
    }

    #[test]
    fn timbre_choices_are_checked() {
        assert!(timbre("harmonic", 7, 0.88, 2.0, None).is_ok());
        assert!(timbre("bell", 7, 0.88, 2.0, None).is_err());
        assert!(timbre("harmonic", 0, 0.88, 2.0, None).is_err());
        assert!(timbre("harmonic", 7, 0.0, 2.0, None).is_err());
        assert!(timbre("stretched", 7, 0.88, 9.0, None).is_err());
        assert!(timbre("harmonic", 7, 0.88, 2.0, Some(&[1.0, -1.0])).is_err());
        assert!(timbre("harmonic", 7, 0.88, 2.0, Some(&[0.0, 0.0])).is_err());
        let t = timbre("harmonic", 7, 0.88, 2.0, Some(&[1.0, 0.5, 0.25])).unwrap();
        assert_eq!(t.ratios, vec![1.0, 2.0, 3.0]);
        assert_eq!(t.amps, vec![1.0, 0.5, 0.25]);
        assert_eq!(timbre("published", 0, 9.0, 2.0, None).unwrap().ratios.len(), 12);
        assert!(timbre("published", 7, 0.88, 2.0, Some(&[1.0])).is_err());
        assert!(Scorer::new(Timbre::harmonic(7, 0.88), 0).is_err());
        assert!(Scorer::new(Timbre::harmonic(7, 0.88), 5000).is_err());
    }

    #[test]
    fn wells_and_dips_report_what_the_viewer_shows() {
        let t = Timbre::harmonic(7, 0.88);
        let out = wells(&t, 2, 0.05, 0.0, 5).unwrap();
        let list = out["wells"].as_array().unwrap();
        assert_eq!(list.len(), 5);
        assert_eq!(list[0]["semitones"][0], 0.0);
        // Lowest first.
        let costs: Vec<f64> = list.iter().map(|w| w["cost"].as_f64().unwrap()).collect();
        assert!(costs.windows(2).all(|w| w[0] <= w[1]));
        assert!(wells(&t, 5, 0.05, 0.0, 5).is_err());
        assert!(wells(&t, 4, 0.01, 0.0, 5).is_err());
        assert!(wells(&t, 2, 0.05, 1.5, 5).is_err());
        assert!(wells(&t, 2, 0.05, 0.0, 0).is_err());
        assert_eq!(out["harmonicity_positions"], harmonicity::FIELD_POSITIONS);

        // One note: the strip's dips are the two-voice wells, the fifth among them.
        let out = dips(&t, &[0.0], 0.0, 2400).unwrap();
        let list = out["dips"].as_array().unwrap();
        assert!(list.iter().any(|d| d["nearest_ratio"] == "3:2"
            && (d["semitones"].as_f64().unwrap() - 7.02).abs() < 0.05));
        assert!(dips(&t, &[], 0.0, 2400).is_err());
        assert!(dips(&t, &[f64::NAN], 0.0, 2400).is_err());
    }

    #[test]
    fn a_found_scale_is_written_compared_and_counted() {
        let t = Timbre::harmonic(7, 0.88);
        let stages = chord_stages("C F G").unwrap();
        assert_eq!(stages.len(), 3);
        assert_eq!(stages[0], vec![0.0, 4.0, 7.0]);
        assert!(stages[2].len() > stages[1].len());
        assert!(chord_stages("C Xq").is_err());
        assert!(chord_stages("  ").is_err());

        let marked = marked_dips(&t, &stages[2], 0.0, 0.25, 2400).unwrap();
        assert!(marked.len() >= 5);
        assert!(marked_dips(&t, &stages[2], 0.0, 1.5, 2400).is_err());
        let text = scl_text(&t, "C F G", &marked, 0.0, 0.25);
        let (description, cents) = scale::parse_scl(&text).unwrap();
        assert_eq!(description, "Scale found from C F G");
        assert!((cents.last().unwrap() - 1200.0).abs() < 1e-6);
        assert!(cents.windows(2).all(|w| w[0] < w[1]));
        assert!(text.contains("! notes: C F G"));

        // C F G stacked hold the notes of C major, so the diatonic scales lead.
        // And all of them were sounding already, which the result says.
        let out = compare(&cents, true, Some(&stages[2]), None, 20.0, 3).unwrap();
        assert_eq!(out["found_notes_already_sounding"], cents.len());
        let best = out["matches"][0]["name"].as_str().unwrap();
        assert!(out["matches"][0]["score"].as_f64().unwrap() > 0.5, "best was {best}");
        assert_eq!(out["scales_from_folder"], 0);
        assert!(compare(&cents, true, None, None, 0.0, 3).is_err());
        assert!(compare(&cents, true, None, None, 15.0, 0).is_err());
        assert!(compare(&cents, true, None, Some(Path::new("no/such/folder")), 15.0, 3).is_err());
        // A scale that does not repeat at the octave is refused, not folded.
        assert!(compare(&[146.3, 1901.955], true, None, None, 15.0, 3).is_err());
        assert!(compare(&vec![100.0; MAX_FOUND + 1], true, None, None, 15.0, 3).is_err());

        let counted = growing(&t, &stages, 0.0, 0.25, 2400).unwrap();
        let rows = counted["stages"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2]["dips_marked"], scale::one_octave(&marked).len());
        assert_eq!(rows[0]["dips_marked"], rows[0]["dips_fixed_depth"]);
    }

    #[test]
    fn the_period_follows_the_timbre() {
        assert_eq!(period_cents(&Timbre::harmonic(7, 0.88)), 1200.0);
        assert_eq!(period_cents(&Timbre::harmonic(1, 0.88)), 1200.0);
        assert_eq!(period_cents(&Timbre::odd(7, 0.88)), 1200.0);
        assert!((period_cents(&Timbre::stretched(7, 0.88, 2.1)) - 1200.0 * 2.1f64.log2()).abs() < 1e-9);
    }
}
