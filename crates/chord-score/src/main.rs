//! `chord-score`: roughness and harmonicity of tone sets, as JSON.

use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::process::ExitCode;

use chord_math::harmonicity;
use chord_score::{Scorer, dips, timbre, wells};

const HELP: &str = "\
chord-score: roughness and harmonicity of tone sets, as JSON

  chord-score score [FILE]     score tone sets, one JSON object per line
                               (standard input when FILE is absent)
  chord-score wells            the wells of a field, lowest first
  chord-score dips             the dips of the scale strip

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
dips:    --notes a,b,c  semitones above middle C  --blend <0-1> (0)  --steps <n> (2400)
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
    };
    while let Some(flag) = raw.next() {
        if !flag.starts_with("--") {
            if args.file.is_some() || args.command != "score" {
                return Err(format!("unexpected {flag:?}"));
            }
            args.file = Some(flag);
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
            writeln!(out, "{}", dips(&t, &args.notes, args.blend, args.steps)?).map_err(io)?;
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!("unknown command {other:?}; try chord-score help")),
    }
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
