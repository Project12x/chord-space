"""Count the scale strip's dips as chords are stacked, for a few progressions.

Asks whether fewer dips are left for a new voice as more notes sound. What
is counted, and what was expected, was fixed beforehand in
docs/scale-export-design.md.

Run from the repo root after `cargo build -p chord-score --release`:
    python tools/dip_count.py
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

SCORER = Path("target/release/chord-score.exe")
OUT = Path("outputs/dip-count/table.md")
PROGRESSIONS = ["C F G", "C Dm Em F G Am", "Dm G C", "C F#", "C Ebm F#"]
BLENDS = ["0", "0.5", "1"]


def main() -> int:
    if not SCORER.exists():
        print(f"{SCORER} not found; build it with: cargo build -p chord-score --release")
        return 1
    rows = [
        "Dips of the scale strip as chords are stacked. Default timbre (7 overtones, roll-off 0.88),",
        "depth cut 0.15. Blend 0 is roughness alone, 1 harmonicity alone.",
        "",
        "- Marked: at least the cut of that stage's deepest dip, on that stage's own scaling (what the strip marks).",
        "- Fixed depth: at least the cut of the first chord's deepest dip, every stage on the first chord's scaling.",
        "- On notes: dips on notes already sounding. Those are dips by construction.",
        "- The two ends of the octave count as one note.",
        "",
        "| chords | blend | stage | notes sounding | marked | on notes | off notes | fixed depth | on notes | off notes |",
        "|---|---|---|---|---|---|---|---|---|---|",
    ]
    for chords in PROGRESSIONS:
        for blend in BLENDS:
            done = subprocess.run(
                [str(SCORER), "dips", "--chords", chords, "--blend", blend, "--growing"],
                capture_output=True, text=True, encoding="utf-8", check=False)
            if done.returncode != 0:
                print(f"chord-score failed for {chords!r}: {done.stderr.strip()}")
                return 1
            for s in json.loads(done.stdout)["stages"]:
                marked, on = s["dips_marked"], s["dips_marked_on_sounding_notes"]
                fixed, fixed_on = s["dips_fixed_depth"], s["dips_fixed_depth_on_sounding_notes"]
                rows.append(f"| {chords} | {blend} | {s['chords']} | {s['notes_sounding']} | {marked} | {on} | "
                            f"{marked - on} | {fixed} | {fixed_on} | {fixed - fixed_on} |")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("\n".join(rows) + "\n", encoding="utf-8", newline="\n")
    print("\n".join(rows[8:]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
