//! Note names, chord symbols and chord types (12 notes per octave).

const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/// Lowest pitch used when voicing a parsed chord (middle C).
pub const BASE_PITCH: i32 = 60;

pub fn note_name(pitch: i32) -> &'static str {
    NOTE_NAMES[pitch.rem_euclid(12) as usize]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChordType {
    pub id: &'static str,
    pub label: &'static str,
    /// Semitones above the root.
    pub intervals: &'static [i32],
    /// Display colour, linear RGB.
    pub colour: [f32; 3],
    /// Accepted chord-symbol suffixes, e.g. "m7" in "Dm7".
    pub suffixes: &'static [&'static str],
}

/// Named chord types. Order matters: where two types share the same notes
/// (C6 and Am7, Csus2 and Gsus4), `classify` returns the earlier one.
pub const TYPES: &[ChordType] = &[
    ChordType { id: "maj", label: "major", intervals: &[0, 4, 7], colour: [0.96, 0.72, 0.20], suffixes: &["", "maj", "M"] },
    ChordType { id: "min", label: "minor", intervals: &[0, 3, 7], colour: [0.25, 0.62, 0.90], suffixes: &["m", "min"] },
    ChordType { id: "dim", label: "diminished", intervals: &[0, 3, 6], colour: [0.90, 0.30, 0.25], suffixes: &["dim"] },
    ChordType { id: "aug", label: "augmented", intervals: &[0, 4, 8], colour: [0.95, 0.95, 0.90], suffixes: &["aug", "+"] },
    ChordType { id: "sus4", label: "sus4", intervals: &[0, 5, 7], colour: [0.45, 0.80, 0.40], suffixes: &["sus4", "sus"] },
    ChordType { id: "sus2", label: "sus2", intervals: &[0, 2, 7], colour: [0.70, 0.85, 0.35], suffixes: &["sus2"] },
    ChordType { id: "dom7", label: "dominant 7", intervals: &[0, 4, 7, 10], colour: [0.98, 0.55, 0.15], suffixes: &["7"] },
    ChordType { id: "maj7", label: "major 7", intervals: &[0, 4, 7, 11], colour: [0.98, 0.80, 0.30], suffixes: &["maj7", "M7"] },
    ChordType { id: "min7", label: "minor 7", intervals: &[0, 3, 7, 10], colour: [0.30, 0.55, 0.95], suffixes: &["m7", "min7"] },
    ChordType { id: "m7b5", label: "half-diminished 7", intervals: &[0, 3, 6, 10], colour: [0.92, 0.45, 0.45], suffixes: &["m7b5"] },
    ChordType { id: "dim7", label: "diminished 7", intervals: &[0, 3, 6, 9], colour: [0.95, 0.95, 0.90], suffixes: &["dim7"] },
    ChordType { id: "mmaj7", label: "minor-major 7", intervals: &[0, 3, 7, 11], colour: [0.25, 0.80, 0.80], suffixes: &["mMaj7", "mM7"] },
    ChordType { id: "maj6", label: "major 6", intervals: &[0, 4, 7, 9], colour: [0.80, 0.85, 0.30], suffixes: &["6"] },
    ChordType { id: "min6", label: "minor 6", intervals: &[0, 3, 7, 9], colour: [0.45, 0.65, 0.80], suffixes: &["m6"] },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Classified {
    /// Index into `TYPES`.
    pub type_index: usize,
    /// Root pitch class, 0..12.
    pub root: i32,
}

fn pitch_class_mask(pitches: impl IntoIterator<Item = i32>) -> u16 {
    pitches.into_iter().fold(0, |mask, p| mask | 1 << p.rem_euclid(12))
}

/// Chord type of a set of pitches, ignoring octave, order and doubled notes.
pub fn classify(pitches: &[i32]) -> Option<Classified> {
    let mask = pitch_class_mask(pitches.iter().copied());
    for (type_index, chord_type) in TYPES.iter().enumerate() {
        for root in 0..12 {
            if pitch_class_mask(chord_type.intervals.iter().map(|i| root + i)) == mask {
                return Some(Classified { type_index, root });
            }
        }
    }
    None
}

/// "C major", or the distinct note names low to high when the chord has no
/// entry in `TYPES`.
pub fn name_chord(pitches: &[i32]) -> String {
    if let Some(c) = classify(pitches) {
        return format!("{} {}", note_name(c.root), TYPES[c.type_index].label);
    }
    let mut sorted = pitches.to_vec();
    sorted.sort_unstable();
    let mut names: Vec<&str> = Vec::new();
    for p in sorted {
        let name = note_name(p);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.join(" ")
}

/// Note name ("C", "F#", "Bb") to pitch class, and how many bytes it used.
fn parse_note(text: &str) -> Option<(i32, usize)> {
    let mut chars = text.chars();
    let base = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    match chars.next() {
        Some('#') => Some(((base + 1) % 12, 2)),
        Some('b') => Some(((base + 11) % 12, 2)),
        _ => Some((base, 1)),
    }
}

/// Fit a voiced chord to `n` voices: pad by repeating its notes an octave
/// higher each time round, or report that it needs more voices.
fn fit(mut pitches: Vec<i32>, n: usize, token: &str) -> Result<Vec<i32>, String> {
    let have = pitches.len();
    if have > n {
        return Err(format!("{token} needs {have} voices"));
    }
    let mut i = 0;
    while pitches.len() < n {
        pitches.push(pitches[i % have] + 12 * (i / have + 1) as i32);
        i += 1;
    }
    Ok(pitches)
}

/// Parse one chord: a symbol ("Dm7", "F#", "Bbmaj7") or a bracketed list of
/// notes or MIDI numbers ("[C E G]", "[60 64 67]").
pub fn parse_chord(token: &str, n: usize) -> Result<Vec<i32>, String> {
    let token = token.trim();
    let unreadable = || format!("can't read \"{token}\"");
    if n == 0 || token.is_empty() {
        return Err(unreadable());
    }

    if let Some(inner) = token.strip_prefix('[') {
        let inner = inner.strip_suffix(']').ok_or_else(unreadable)?;
        let mut pitches: Vec<i32> = Vec::new();
        for part in inner.split(|c: char| c.is_whitespace() || c == ',').filter(|p| !p.is_empty()) {
            if let Ok(number) = part.parse::<i32>() {
                if !(0..=127).contains(&number) {
                    return Err(unreadable());
                }
                pitches.push(number);
            } else {
                let (pc, used) = parse_note(part).ok_or_else(unreadable)?;
                if used != part.len() {
                    return Err(unreadable());
                }
                // Each named note goes at or above the one before it.
                let floor = pitches.last().copied().unwrap_or(BASE_PITCH);
                pitches.push(floor + (pc - floor).rem_euclid(12));
            }
        }
        if pitches.is_empty() {
            return Err(unreadable());
        }
        return fit(pitches, n, token);
    }

    let (root, used) = parse_note(token).ok_or_else(unreadable)?;
    let suffix = &token[used..];
    let chord_type = TYPES
        .iter()
        .find(|t| t.suffixes.contains(&suffix))
        .ok_or_else(unreadable)?;
    let pitches = chord_type.intervals.iter().map(|i| BASE_PITCH + root + i).collect();
    fit(pitches, n, token)
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Progression {
    pub chords: Vec<Vec<i32>>,
    pub errors: Vec<String>,
}

/// Parse one chord at its own size: the smallest voice count from 2 to 6
/// that fits it, so nothing is padded.
pub fn parse_chord_any(token: &str) -> Result<Vec<i32>, String> {
    let mut result = parse_chord(token, 2);
    for n in 3..=6 {
        if result.is_ok() {
            break;
        }
        result = parse_chord(token, n);
    }
    result
}

/// Like `parse_progression`, but each chord keeps its own size.
pub fn parse_progression_any(text: &str) -> Progression {
    let mut out = Progression::default();
    for token in split_tokens(text) {
        match parse_chord_any(&token) {
            Ok(pitches) => out.chords.push(pitches),
            Err(message) => out.errors.push(message),
        }
    }
    out
}

/// Parse chords separated by spaces, commas or bar lines. Unreadable chords
/// are reported in `errors` and skipped.
pub fn parse_progression(text: &str, n: usize) -> Progression {
    let mut out = Progression::default();
    for token in split_tokens(text) {
        match parse_chord(&token, n) {
            Ok(pitches) => out.chords.push(pitches),
            Err(message) => out.errors.push(message),
        }
    }
    out
}

fn split_tokens(text: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_brackets = false;
    for c in text.chars() {
        let separator = c.is_whitespace() || c == ',' || c == '|';
        if separator && !in_brackets {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            continue;
        }
        match c {
            '[' => in_brackets = true,
            ']' => in_brackets = false,
            _ => {}
        }
        current.push(c);
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

#[cfg(test)]
mod tests {
    #[test]
    fn chords_parse_at_their_own_size() {
        assert_eq!(parse_chord_any("C").unwrap(), vec![60, 64, 67]);
        assert_eq!(parse_chord_any("Cmaj7").unwrap().len(), 4);
        assert_eq!(parse_chord_any("[C G]").unwrap(), vec![60, 67]);
        assert_eq!(parse_chord_any("Xq").unwrap_err(), "can't read \"Xq\"");
        let r = parse_progression_any("C Dm7, Xq | [C G]");
        assert_eq!(r.chords.iter().map(Vec::len).collect::<Vec<_>>(), vec![3, 4, 2]);
        assert_eq!(r.errors.len(), 1);
    }

    use super::*;

    #[test]
    fn parses_symbols() {
        assert_eq!(parse_chord("C", 3).unwrap(), vec![60, 64, 67]);
        assert_eq!(parse_chord("F#m", 3).unwrap(), vec![66, 69, 73]);
        assert_eq!(parse_chord("Bbmaj7", 4).unwrap(), vec![70, 74, 77, 81]);
        assert_eq!(parse_chord("C", 4).unwrap(), vec![60, 64, 67, 72]);
        assert_eq!(parse_chord("C", 6).unwrap(), vec![60, 64, 67, 72, 76, 79]);
        assert_eq!(parse_chord("Bm7b5", 4).unwrap(), vec![71, 74, 77, 81]);
    }

    #[test]
    fn parses_note_lists() {
        assert_eq!(parse_chord("[C E G]", 3).unwrap(), vec![60, 64, 67]);
        assert_eq!(parse_chord("[E G C]", 3).unwrap(), vec![64, 67, 72]);
        assert_eq!(parse_chord("[60 63 67]", 3).unwrap(), vec![60, 63, 67]);
        assert_eq!(parse_chord("[C G]", 2).unwrap(), vec![60, 67]);
    }

    #[test]
    fn too_many_notes_is_an_error() {
        assert_eq!(parse_chord("Cmaj7", 3).unwrap_err(), "Cmaj7 needs 4 voices");
        assert_eq!(parse_chord("[C E G B]", 3).unwrap_err(), "[C E G B] needs 4 voices");
        assert_eq!(parse_chord("C", 2).unwrap_err(), "C needs 3 voices");
    }

    #[test]
    fn garbage_is_reported_not_thrown() {
        let r = parse_progression("Dm7 Xq G7 ,, ", 4);
        assert_eq!(r.chords.len(), 2);
        assert_eq!(r.errors, vec!["can't read \"Xq\"".to_string()]);
        assert_eq!(parse_progression("", 4), Progression::default());
        for bad in ["[", "[]", "[C E", "H", "C#x", "[999]", "[C Ez]", "é", "]"] {
            assert!(parse_chord(bad, 3).is_err(), "{bad}");
        }
    }

    #[test]
    fn progression_splits_outside_brackets() {
        let r = parse_progression("Dm | [C E G], G", 3);
        assert_eq!(r.errors, Vec::<String>::new());
        assert_eq!(r.chords, vec![vec![62, 65, 69], vec![60, 64, 67], vec![67, 71, 74]]);
    }

    #[test]
    fn names() {
        assert_eq!(name_chord(&[64, 67, 72]), "C major");
        assert_eq!(name_chord(&[60, 60, 64, 67]), "C major");
        assert!(name_chord(&[62, 65, 68, 71]).ends_with("diminished 7"));
        assert_eq!(name_chord(&[60, 61, 62]), "C C# D");
        assert_eq!(name_chord(&[-3, 0, 4]), "A minor");
    }

    #[test]
    fn every_type_is_recognised_in_all_transpositions() {
        for (index, chord_type) in TYPES.iter().enumerate() {
            for root in 0..12 {
                let pitches: Vec<i32> = chord_type.intervals.iter().map(|i| 60 + root + i).collect();
                let found = classify(&pitches).expect("known chord");
                let found_type = TYPES[found.type_index];
                // Same notes; identical type and root unless an earlier
                // entry shares the notes (6 and m7, sus2 and sus4, or a
                // symmetric chord's other roots).
                let found_notes = pitch_class_mask(found_type.intervals.iter().map(|i| found.root + i));
                assert_eq!(found_notes, pitch_class_mask(pitches.iter().copied()));
                assert!(found.type_index <= index, "{} at {root}", chord_type.id);
                if !["maj6", "min6", "sus2", "aug", "dim7"].contains(&chord_type.id) {
                    assert_eq!((found.type_index, found.root), (index, root as i32), "{}", chord_type.id);
                }
            }
        }
    }

    #[test]
    fn suffixes_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for chord_type in TYPES {
            for suffix in chord_type.suffixes {
                assert!(seen.insert(suffix), "duplicate suffix {suffix}");
            }
        }
    }
}
