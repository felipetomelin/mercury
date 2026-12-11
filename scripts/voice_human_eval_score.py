#!/usr/bin/env python3
"""Scores HUMAN recordings for the dictation acceptance test (docs/dev/voice-human-eval.md).

Usage:
  python3 scripts/voice_human_eval_score.py --model ggml-small-q5_1.bin --audio recordings/ [--prompt-file vocab.txt] [--out report.json]

Expects recordings/01.wav .. 25.wav (any format ffmpeg reads; converted to 16 kHz mono in a temp dir).
Runs whisper-cli locally (no network), applies the real Rust post-processor
(src/voice/transcript_text.rs, compiled with rustc into a tiny filter), and reports WER and literal
preservation, raw vs post-processed, plus the ADR acceptance verdict. Recordings are never copied
into the repo or modified. Pure local; does not open the microphone."""
import argparse, json, pathlib, re, subprocess, sys, tempfile, unicodedata

ROOT = pathlib.Path(__file__).resolve().parent.parent
PHRASES = json.load(open(ROOT / "scripts" / "voice_human_eval_phrases.json"))
THRESHOLD_LITERAL = 0.80   # ADR 0001: preserve commands/paths/identifiers; proposed gate, tune with the owner
THRESHOLD_WER = 0.25

def norm(t):
    t = re.sub(r"[^\w\s]", " ", unicodedata.normalize("NFKC", t).lower()); return t.split()
def wer(ref, hyp):
    r, h = norm(ref), norm(hyp); d = list(range(len(h) + 1))
    for i in range(1, len(r) + 1):
        p, d[0] = d[0], i
        for j in range(1, len(h) + 1):
            p, d[j] = d[j], min(d[j] + 1, d[j-1] + 1, p + (r[i-1] != h[j-1]))
    return d[len(h)], len(r)
def strict(lit, hyp): return lit.lower() in hyp.lower()
def spoken(text): return re.sub(r"\s+", " ", text)

def build_filter(tmp):
    exe = tmp / "post_filter"
    main = tmp / "post_filter.rs"
    main.write_text('''#[path = "%s"]
mod transcript_text;
use std::io::BufRead;
fn main() {
    for l in std::io::stdin().lock().lines() {
        let s = l.unwrap().replace("\\\\n", "\\n");
        println!("{}", transcript_text::spoken_symbols_to_text(&s).replace('\\n', "\\\\n"));
    }
}
''' % (ROOT / "src" / "voice" / "transcript_text.rs"))
    subprocess.run(["rustc", "--edition", "2021", "-O", "-A", "warnings", str(main), "-o", str(exe)], check=True)
    return exe

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", required=True); ap.add_argument("--audio", required=True)
    ap.add_argument("--prompt-file"); ap.add_argument("--out"); ap.add_argument("--threads", default="4")
    a = ap.parse_args()
    audio = pathlib.Path(a.audio); prompt = open(a.prompt_file).read().strip() if a.prompt_file else None
    rows = []
    with tempfile.TemporaryDirectory() as td:
        td = pathlib.Path(td); filt = build_filter(td)
        for p in PHRASES:
            src = next(iter(sorted(audio.glob(f"{p['id']:02d}.*"))), None)
            if not src: print(f"missing {p['id']:02d}.*", file=sys.stderr); continue
            wav = td / f"{p['id']:02d}.wav"
            subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(src), "-ar", "16000", "-ac", "1", str(wav)], check=True)
            cmd = ["whisper-cli", "-m", a.model, "-l", "pt", "-nt", "-np", "-t", a.threads, "-f", str(wav)]
            if prompt: cmd += ["--prompt", prompt]
            raw = " ".join(subprocess.run(cmd, capture_output=True, text=True, check=True).stdout.split())
            post = subprocess.run([str(filt)], input=raw + "\n", capture_output=True, text=True, check=True).stdout.rstrip("\n")
            wav.unlink()
            rows.append(dict(id=p["id"], ref=p["text"], literals=p["literals"], raw=raw, post=post))
    def agg(key):
        E = N = L = S = 0
        for r in rows:
            e, n = wer(r["ref"], r[key]); E += e; N += n
            L += len(r["literals"]); S += sum(strict(l, r[key]) for l in r["literals"])
        return dict(wer=round(E / N, 3) if N else None, literal_rate=round(S / L, 3) if L else None, literals=L)
    rep = dict(label="HUMAN-recordings", model=a.model, prompt=bool(prompt), n_phrases=len(rows), raw=agg("raw"), post=agg("post"), clips=rows)
    ok = len(rows) >= 20 and rep["post"]["literal_rate"] >= THRESHOLD_LITERAL and rep["post"]["wer"] <= THRESHOLD_WER
    rep["verdict"] = "PASS (proposed gate)" if ok else "FAIL or incomplete (need >=20 phrases, literals>=%.0f%%, WER<=%.2f)" % (THRESHOLD_LITERAL * 100, THRESHOLD_WER)
    for r in rows:
        miss = [l for l in r["literals"] if not strict(l, r["post"])]
        print(f"{r['id']:02d} {'OK ' if not miss else 'MISS'} {r['post']}" + (f"   <- faltou: {miss}" if miss else ""))
    print(json.dumps({k: rep[k] for k in ("model", "prompt", "n_phrases", "raw", "post", "verdict")}, ensure_ascii=False, indent=1))
    if a.out: json.dump(rep, open(a.out, "w"), ensure_ascii=False, indent=1)

main()
