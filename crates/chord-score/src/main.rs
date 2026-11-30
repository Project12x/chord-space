//! `chord-score`: roughness and harmonicity of tone sets, as JSON.

use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::process::ExitCode;

use chord_math::harmonicity;
use std::path::{Path, PathBuf};

use chord_math::scale;
use chord_score::{
    Scorer, chord_stages, compare, dips, growing, marked_dips, scl_text, timbre, wells,
};

const HELP: &str = "\
chord-score: roughness and harmonicity of tone sets, as JSON

  chord-score score [FILE]     score tone sets, one JSON object per line
                               (standard input when FILE is absent)
  chord-score wells            the wells of a field, lowest first
  chord-score dips             the dips of the scale strip
  chord-score compare          the named scales closest to a found scale

Input lines for `score`:
  {\"id\": anything, \"pitches\": [0, 4, 7], \"unit\": \"semitones\", \"ref_hz\": 261.63}
  unit: semitones (default), cents, octaves (all above ref_hz, middle C if
  absent), midi, hz. The first output line says what made the numbers; then
  one line per input line, with an `error` field for a line that is wrong.
  Exit code 2 if any line had an error.

Timbre, for every command:
  --timbre harmonic|odd|stretched|published   (default harmonic)
  --partials <1-32>       overtones counting the fundamental (default 7)
  --rolloff <0-1>         each overtone's strength against the last (0.88)
  --octave <1.5-3>        size of the octave for the stretched timbre (2.1)
  --amps a,b,c            overtone strengths outright; sets the count too

score:   --positions <12-4800>   template positions round the circle (1200)
wells:   --voices <2-4> (3)  --blend <0-1> (0)  --step <semitones>  --limit <n> (20)
dips:    --notes a,b,c  semitones above middle C, or --chords \"C F G\"
         --blend <0-1> (0)  --steps <n> (2400)  --cut <0-1> (0.15)
         --scl FILE   also write the marked dips as a Scala file (never
                      over an existing file)
         --growing    with --chords: count the dips after the first chord,
                      the first two, and so on
compare: the found scale from --chords or --notes (with --blend, --cut), or
         --scl FILE to read one
         --scales FOLDER  also compare with every .scl file in a folder
         --tolerance <cents> (15)  --top <n> (8)
";

struct Args {
    command: String,
    file: Option<String>,
    kind: String,
    partials: usize,
    rolloff: f64,
    octave: f64,
    amps: Option<Vec<f64>>,
    positions: usize,
    voices: usize,
    blend: f32,
    step: Option<f64>,
    limit: usize,
    notes: Vec<f64>,
    steps: usize,
    chords: Option<String>,
    cut: f64,
    scl: Option<PathBuf>,
    growing: bool,
    scales: Option<PathBuf>,
    tolerance: f64,
    top: usize,
}

fn list(text: &str, flag: &str) -> Result<Vec<f64>, String> {
    text.split(',')
        .map(|part| part.trim().parse::<f64>().map_err(|_| format!("{flag}: {part:?} is not a number")))
        .collect()
}

fn parse(mut raw: impl Iterator<Item = String>) -> Result<Args, String> {
    let command = raw.next().ok_or("no command")?;
    let mut args = Args {
        command,
        file: None,
        kind: "harmonic".into(),
        partials: 7,
        rolloff: 0.88,
        octave: 2.1,
        amps: None,
        positions: harmonicity::POSITIONS,
        voices: 3,
        blend: 0.0,
        step: None,
        limit: 20,
        notes: Vec::new(),
        steps: 2400,
        chords: None,
        cut: 0.15,
        scl: None,
        growing: false,
        scales: None,
        tolerance: 15.0,
        top: 8,
    };
    while let Some(flag) = raw.next() {
        if !flag.starts_with("--") {
            if args.file.is_some() || args.command != "score" {
                return Err(format!("unexpected {flag:?}"));
            }
            args.file = Some(flag);
            continue;
        }
        if flag == "--growing" {
            args.growing = true;
            continue;
        }
        let value = raw.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let number = |v: &str| v.parse::<f64>().map_err(|_| format!("{flag}: {v:?} is not a number"));
        let count = |v: &str| v.parse::<usize>().map_err(|_| format!("{flag}: {v:?} is not a whole number"));
        match flag.as_str() {
            "--timbre" => args.kind = value,
            "--partials" => args.partials = count(&value)?,
            "--rolloff" => args.rolloff = number(&value)?,
            "--octave" => args.octave = number(&value)?,
            "--amps" => args.amps = Some(list(&value, "--amps")?),
            "--positions" => args.positions = count(&value)?,
            "--voices" => args.voices = count(&value)?,
            "--blend" => args.blend = number(&value)? as f32,
            "--step" => args.step = Some(number(&value)?),
            "--limit" => args.limit = count(&value)?,
            "--notes" => args.notes = list(&value, "--notes")?,
            "--steps" => args.steps = count(&value)?,
            "--chords" => args.chords = Some(value),
            "--cut" => args.cut = number(&value)?,
            "--scl" => args.scl = Some(PathBuf::from(value)),
            "--scales" => args.scales = Some(PathBuf::from(value)),
            "--tolerance" => args.tolerance = number(&value)?,
            "--top" => args.top = count(&value)?,
            other => return Err(format!("unknown flag {other}")),
        }
    }
    Ok(args)
}

fn run() -> Result<ExitCode, String> {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.is_empty() || raw.iter().any(|a| matches!(a.as_str(), "help" | "--help" | "-h")) {
        print!("{HELP}");
        return Ok(ExitCode::SUCCESS);
    }
    let args = parse(raw.into_iter())?;
    let t = timbre(&args.kind, args.partials, args.rolloff, args.octave, args.amps.as_deref())?;
    let stdout = std::io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let io = |e: std::io::Error| e.to_string();
    match args.command.as_str() {
        "score" => {
            let scorer = Scorer::new(t, args.positions)?;
            let errors = match &args.file {
                Some(path) => {
                    let file = File::open(path).map_err(|e| format!("{path}: {e}"))?;
                    scorer.run(BufReader::new(file), &mut out).map_err(io)?
                }
                None => scorer.run(std::io::stdin().lock(), &mut out).map_err(io)?,
            };
            out.flush().map_err(io)?;
            Ok(if errors == 0 { ExitCode::SUCCESS } else { ExitCode::from(2) })
        }
        "wells" => {
            let step = args.step.unwrap_or(match args.voices {
                2 => 0.01,
                3 => 0.05,
                _ => 0.125,
            });
            writeln!(out, "{}", wells(&t, args.voices, step, args.blend, args.limit)?).map_err(io)?;
            Ok(ExitCode::SUCCESS)
        }
        "dips" => {
            let (stages, source) = strip_notes(&args)?;
            let notes = stages.last().ok_or("no notes")?;
            if args.growing {
                if args.chords.is_none() {
                    return Err("--growing needs --chords".into());
                }
                writeln!(out, "{}", growing(&t, &stages, args.blend, args.cut, args.steps)?).map_err(io)?;
            } else {
                writeln!(out, "{}", dips(&t, notes, args.blend, args.steps)?).map_err(io)?;
            }
            if let Some(path) = &args.scl {
                let marked = marked_dips(&t, notes, args.blend, args.cut, args.steps)?;
                let text = scl_text(&t, &source, &marked, args.blend, args.cut);
                // Never over an existing file.
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                file.write_all(text.as_bytes()).map_err(io)?;
                eprintln!("chord-score: wrote {}", path.display());
            }
            Ok(ExitCode::SUCCESS)
        }
        "compare" => {
            let folder = args.scales.as_deref();
            let result = match &args.scl {
                // A file's first note is a note of the scale without being listed.
                Some(path) => compare(&read_scl(path)?, true, None, folder, args.tolerance, args.top)?,
                None => {
                    let (stages, _) = strip_notes(&args)?;
                    let notes = stages.last().ok_or("no notes")?;
                    let marked = marked_dips(&t, notes, args.blend, args.cut, args.steps)?;
                    let found: Vec<f64> = marked.iter().map(|d| d.semis * 100.0).collect();
                    compare(&found, false, Some(notes), folder, args.tolerance, args.top)?
                }
            };
            writeln!(out, "{result}").map_err(io)?;
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!("unknown command {other:?}; try chord-score help")),
    }
}

/// The notes of the strip from `--chords` (one stage per chord) or
/// `--notes` (one stage), and a label for them.
fn strip_notes(args: &Args) -> Result<(Vec<Vec<f64>>, String), String> {
    match &args.chords {
        Some(_) if !args.notes.is_empty() => Err("give --chords or --notes, not both".into()),
        Some(text) => Ok((chord_stages(text)?, text.trim().to_string())),
        None => Ok((vec![args.notes.clone()], format!("{:?} semitones above middle C", args.notes))),
    }
}

/// The pitches of a Scala file, in cents.
fn read_scl(path: &Path) -> Result<Vec<f64>, String> {
    Ok(scale::read_scl(path).map_err(|e| format!("{}: {e}", path.display()))?.1)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("chord-score: {message}");
            ExitCode::FAILURE
        }
    }
}
