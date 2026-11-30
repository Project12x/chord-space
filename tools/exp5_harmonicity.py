"""Does harmonicity come out of cooling under a pair cost alone?

Scores the saved grids of Exp 5 (Theory-Workbench, mft-suite, read-only)
with `chord-score`. The readings were fixed before the first run, in
docs/scorer-design.md. Nothing in Exp 5 is re-run.

A grid is 100 x 100 pitches, x = log2(f / 300 Hz). A junction is a 2 x 2
block (wrapping at the edges, as Exp 5 does) holding exactly three distinct
notes, which is Exp 5's definition; blocks of four are reported beside
them. Two cells are the same note when their pitches, octaves set aside,
are within TOLERANCE semitones. Each junction is scored at its actual
pitches, one per distinct note. The control is the same grid with its cells
shuffled.

Three-note and four-note blocks are never pooled for a verdict: a settled
grid's blocks are mostly three-note and a shuffled grid's mostly four-note,
and sets of three score higher than sets of four whatever they are, so a
pooled mean is above the control for that reason alone. (The first version
of this script pooled them; an independent review caught it. The pooled
number is still written, marked as such.)

What a difference can show: every pair of cells in a 2 x 2 block is a pair
of neighbours with its own pair cost, so harmonic junctions are what a pair
cost would give. Settled above shuffled says the pair cost is enough to
produce harmonic sets. It cannot say whether anything collective is at
work beyond the pairs.

Run from the repo root after `cargo build -p chord-score --release`:
    python tools/exp5_harmonicity.py
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

import numpy as np

EXP5 = Path("D:/Code/Theory-Workbench/experiments/mft-suite/artifacts/exp5")
TOLERANCE = 0.5      # semitones; half of one step of a 12-note division
SEED = 20261130
CLEAR = 7            # settled above shuffled in at least this many of 8 starts


def blocks(x: np.ndarray) -> np.ndarray:
    """Every 2 x 2 block as a row of four pitches, wrapping at the edges."""
    return np.stack([x, np.roll(x, -1, 0), np.roll(x, -1, 1),
                     np.roll(np.roll(x, -1, 0), -1, 1)], axis=-1).reshape(-1, 4)


def distinct(block: np.ndarray) -> np.ndarray:
    """True where a cell is not the same note as any earlier cell of its block."""
    pc = (12.0 * block) % 12.0
    keep = np.ones(block.shape, dtype=bool)
    for i in range(1, 4):
        for j in range(i):
            gap = np.abs(pc[:, i] - pc[:, j])
            keep[:, i] &= np.minimum(gap, 12.0 - gap) > TOLERANCE
    return keep


def junction_sets(x: np.ndarray) -> list[list[float]]:
    block = blocks(x)
    keep = distinct(block)
    rows = np.nonzero(keep.sum(axis=1) >= 3)[0]      # threes and fours; told apart later
    return [[round(float(p), 6) for p in block[r][keep[r]]] for r in rows]


def score(scorer: Path, amps: list[float], sets: list[list[float]], ref_hz: float):
    """(harmonicity, roughness, voices) arrays for the sets, and the tool's
    header. A set the scorer refuses is NaN and is left out of the means."""
    if not sets:
        return np.zeros(0), np.zeros(0), np.zeros(0, dtype=int), None
    lines = "\n".join(json.dumps({"pitches": s, "unit": "octaves", "ref_hz": ref_hz}) for s in sets)
    done = subprocess.run(
        [str(scorer), "score", "--amps", ",".join(repr(a) for a in amps)],
        input=lines, capture_output=True, text=True, encoding="utf-8", check=False)
    if done.returncode not in (0, 2):      # 2: some lines had errors
        raise SystemExit(f"chord-score failed ({done.returncode}): {done.stderr.strip()[:300]}")
    out = [json.loads(line) for line in done.stdout.splitlines()]
    header, rows = out[0], out[1:]
    if len(rows) != len(sets):
        raise SystemExit(f"chord-score returned {len(rows)} lines for {len(sets)} sets")
    return (np.array([r.get("harmonicity", np.nan) for r in rows]),
            np.array([r.get("roughness", np.nan) for r in rows]),
            np.array([len(s) for s in sets]), header)


def summarise(h, r, v, with_roughness=True):
    def mean(a):
        a = a[np.isfinite(a)]
        return float(a.mean()) if a.size else None

    def part(n):
        return {"count": int((v == n).sum()), "harmonicity": mean(h[v == n]),
                "roughness": mean(r[v == n]) if with_roughness else None}
    return {"blocks": int(h.size), "refused": int((~np.isfinite(h)).sum()),
            "pooled_harmonicity": mean(h), "three_note": part(3), "four_note": part(4)}


def scale_of(x: np.ndarray, k: int) -> list[float]:
    """The notes of a grid that settled into k steps per octave: one pitch
    per used step, the circular mean of its cells, in octaves."""
    phase = np.angle(np.exp(2j * np.pi * k * x.ravel()).mean()) / (2 * np.pi * k)
    step = np.round(k * (x - phase)).astype(int) % k
    notes = []
    for s in np.unique(step):
        cells = x[step == s]
        notes.append(float(np.angle(np.exp(2j * np.pi * cells).mean()) / (2 * np.pi)) % 1.0)
    return [round(n, 6) for n in sorted(notes)]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--exp5", type=Path, default=EXP5, help="the Exp 5 artifacts folder")
    ap.add_argument("--scorer", type=Path, default=Path("target/release/chord-score.exe"))
    ap.add_argument("--out", type=Path, default=Path("outputs/exp5-harmonicity"))
    args = ap.parse_args()
    if not args.scorer.exists():
        print(f"{args.scorer} not found; build it with: cargo build -p chord-score --release")
        return 1

    cfg = json.loads((args.exp5 / "config_resolved.json").read_text(encoding="utf-8"))
    metrics = json.loads((args.exp5 / "metrics.json").read_text(encoding="utf-8"))
    division = {(r["arm"], r["temperature"], r["start"]): r["division"] for r in metrics["runs"]}
    amps, ref_hz, stretch = cfg["amplitudes"], cfg["reference_hz"], cfg["stretch"]
    grids = np.load(args.exp5 / "grids.npz")
    rng = np.random.default_rng(SEED)

    runs, header = [], None
    for index, key in enumerate(grids.files):
        arm, t_text, start_text = key.split("_")
        temperature, start = float(t_text[1:]), int(start_text[5:])
        x = grids[key].astype(np.float64)
        # Blocks are chosen once per grid and shuffled once. The stretched
        # arm's octave is 2^stretch, so its notes are told apart on that
        # octave: dividing every pitch by the stretch makes it an ordinary
        # octave and turns the arm's overtones into a harmonic series.
        own = x / stretch if arm == "stretched" else x
        shuffled = rng.permutation(own.ravel()).reshape(own.shape)
        chosen, control_chosen = junction_sets(own), junction_sets(shuffled)
        k = division.get((arm, temperature, start))
        # The same blocks are then scored twice for the stretched arm: at
        # their real pitches (harmonic template against stretched overtones)
        # and on the arm's own octave (template matches the timbre).
        readings = [(arm, 1.0)]
        if arm == "stretched":
            readings = [("stretched", stretch), ("stretched, own octave", 1.0)]
        for label, factor in readings:
            def real(sets):
                return [[round(p * factor, 6) for p in one] for one in sets]
            settled = score(args.scorer, amps, real(chosen), ref_hz)
            control = score(args.scorer, amps, real(control_chosen), ref_hz)
            header = header or settled[3] or control[3]
            # Roughness depends on register, so it is only meaningful at the
            # real pitches.
            at_real = label != "stretched, own octave"
            scale = None
            if k and arm != "stretched":
                # Written for the record only: it has no control to read it against.
                notes = scale_of(x, k)
                h, _, _, _ = score(args.scorer, amps, [notes], ref_hz)
                scale = {"division": k, "notes_used": len(notes), "harmonicity": float(h[0])}
            runs.append({"arm": label, "temperature": temperature, "start": start, "division": k,
                         "settled": summarise(*settled[:3], at_real),
                         "shuffled": summarise(*control[:3], at_real), "scale": scale})
        print(f"{index + 1}/{len(grids.files)} {key}", flush=True)

    arms = list(dict.fromkeys(r["arm"] for r in runs))
    temps = sorted({r["temperature"] for r in runs})

    def compare(here, size, key="harmonicity"):
        pairs = [(r["settled"][size][key], r["shuffled"][size][key]) for r in here]
        diffs = [a - b for a, b in pairs if a is not None and b is not None]
        above = sum(d > 0 for d in diffs)
        return {"starts_scored": len(diffs), "starts_above": above,
                "clear": above >= CLEAR, "clearly_below": len(diffs) - above >= CLEAR,
                "mean_difference": float(np.mean(diffs)) if diffs else None}

    table = []
    for arm in arms:
        for t in temps:
            here = [r for r in runs if r["arm"] == arm and r["temperature"] == t]
            pooled = [r["settled"]["pooled_harmonicity"] - r["shuffled"]["pooled_harmonicity"]
                      for r in here if r["settled"]["pooled_harmonicity"] is not None]
            table.append({
                "arm": arm, "temperature": t, "starts": len(here),
                "three_note": compare(here, "three_note"), "four_note": compare(here, "four_note"),
                "three_note_roughness": compare(here, "three_note", "roughness"),
                "three_note_share_settled": float(np.mean(
                    [r["settled"]["three_note"]["count"] / max(1, r["settled"]["blocks"]) for r in here])),
                "three_note_share_shuffled": float(np.mean(
                    [r["shuffled"]["three_note"]["count"] / max(1, r["shuffled"]["blocks"]) for r in here])),
                "mean_three_note_blocks_settled": float(np.mean(
                    [r["settled"]["three_note"]["count"] for r in here])),
                "pooled_mean_difference_not_a_fair_comparison": float(np.mean(pooled)) if pooled else None,
                "starts_with_12_notes": sum(r["division"] == 12 for r in here),
            })

    # The trend the design asked for: is the gain larger in the colder runs?
    trend = {}
    for arm in arms:
        rows = [row for row in table if row["arm"] == arm]
        cold = [row["three_note"]["mean_difference"] for row in rows[:3]]
        hot = [row["three_note"]["mean_difference"] for row in rows[-3:]]
        if all(v is not None for v in cold + hot):
            trend[arm] = {"coldest_three_temperatures": float(np.mean(cold)),
                          "hottest_three_temperatures": float(np.mean(hot))}

    args.out.mkdir(parents=True, exist_ok=True)
    result = {
        "question": "Does harmonicity come out of cooling under a pair cost alone?",
        "design": "docs/scorer-design.md",
        "source": str(args.exp5), "source_labels": metrics.get("labels"),
        "tolerance_semitones": TOLERANCE, "shuffle_seed": SEED, "clear_means_at_least": CLEAR,
        "note": "45 arm-and-temperature cells are tested, so one or two would pass the "
                "7-of-8 rule by chance; read the pattern across cells, not one cell.",
        "scorer": header, "trend_three_note": trend, "table": table, "runs": runs,
    }
    (args.out / "results.json").write_text(json.dumps(result, indent=1), encoding="utf-8")

    def f(v):
        return "-" if v is None else f"{v:+.3f}"

    def verdict(c):
        return "above" if c["clear"] else "below" if c["clearly_below"] else "no"
    lines = ["Harmonicity of junctions, settled minus shuffled, in bits. Three-note blocks are",
             "the verdict; four-note blocks are beside them. Starts above are out of 8.",
             "",
             "| arm | T | 3-note difference | starts above | verdict | 4-note difference | starts above | "
             "3-note roughness difference | 3-note blocks per grid | starts with 12 notes |",
             "|---|---|---|---|---|---|---|---|---|---|"]
    for row in table:
        three, four = row["three_note"], row["four_note"]
        lines.append(f"| {row['arm']} | {row['temperature']} | {f(three['mean_difference'])} | "
                     f"{three['starts_above']} | {verdict(three)} | {f(four['mean_difference'])} | "
                     f"{four['starts_above']} | {f(row['three_note_roughness']['mean_difference'])} | "
                     f"{row['mean_three_note_blocks_settled']:.0f} | {row['starts_with_12_notes']} |")
    (args.out / "table.md").write_text("\n".join(lines) + "\n", encoding="utf-8")

    try:
        import matplotlib
        matplotlib.use("Agg")
        import matplotlib.pyplot as plt
    except ImportError:
        print("matplotlib not installed; no figure written")
        return 0
    fig, axes = plt.subplots(1, len(arms), figsize=(3.4 * len(arms), 3.6), sharey=True)
    for ax, arm in zip(np.atleast_1d(axes), arms):
        for r in runs:
            a, b = r["settled"]["three_note"]["harmonicity"], r["shuffled"]["three_note"]["harmonicity"]
            if r["arm"] == arm and a is not None and b is not None:
                ax.plot(r["temperature"], a - b,
                        "o", ms=3, color="#1f7a8c" if r["division"] == 12 else "#9aa5a8")
        rows = [row for row in table if row["arm"] == arm
                and row["three_note"]["mean_difference"] is not None]
        ax.plot([row["temperature"] for row in rows],
                [row["three_note"]["mean_difference"] for row in rows],
                "-", color="#d1603d", lw=1.5)
        ax.axhline(0.0, color="k", lw=0.6)
        ax.set_title(arm, fontsize=9)
        ax.set_xlabel("temperature of the run")
    np.atleast_1d(axes)[0].set_ylabel("three-note junction harmonicity,\nsettled minus shuffled (bits)")
    fig.suptitle("Exp 5 grids scored for harmonicity. Dots: one start (teal = settled into 12 notes). "
                 "Line: mean of the starts.", fontsize=8)
    fig.tight_layout()
    fig.savefig(args.out / "figure.png", dpi=130)
    return 0


if __name__ == "__main__":
    sys.exit(main())
