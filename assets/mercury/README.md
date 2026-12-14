# Public presentation assets

`hero.svg` and `social-preview.svg` are original vector artwork for Mercury.
`usage.png`, `crons.png`, `knowledge.png` and `attention.png` are produced from the application's
actual renderer, with fictional demo data, in English (the default interface
language). They contain no personal sessions, tokens, account identifiers or
vault contents. `usage-pt-br.png` and `ide-desktop-pt-br.png` show the optional
PT-BR interface and are used by the PT-BR README and as language examples in the
English one. `social-preview.png` is ready for GitHub's social preview UI.

To regenerate the screenshots, from the repository root:

```sh
MERCURY_README_FRAMES=/tmp/mercury-readme-frames MERCURY_README_LANGUAGE=en \
  cargo test --bin mercury export_public_readme_frames -- --ignored
python3 scripts/render_readme_assets.py --frames /tmp/mercury-readme-frames
```

For the PT-BR example, export the frames with `MERCURY_README_LANGUAGE=pt-BR`
into another directory, render into a scratch output directory and keep only the
Usage image:

```sh
MERCURY_README_FRAMES=/tmp/mercury-readme-frames-pt MERCURY_README_LANGUAGE=pt-BR \
  cargo test --bin mercury export_public_readme_frames -- --ignored
python3 scripts/render_readme_assets.py --frames /tmp/mercury-readme-frames-pt \
  --output /tmp/mercury-readme-pt
cp /tmp/mercury-readme-pt/usage.png assets/mercury/usage-pt-br.png
```

The optional Python renderer needs Pillow. On Linux, pass
`--font /path/to/monospace.ttf` if DejaVu Sans Mono is unavailable.
PNG text can vary slightly across font installations; the UI frame data is
exported directly from Rust. No agents, models or network services are invoked.

`attention.png` is the session sidebar sorted by attention (needs you, finished
and unseen, working), exported by the same test with four fictional sessions.

## Web IDE screenshots

`ide-desktop.png` (1440x900), `ide-desktop-pt-br.png` (the same view with the\nEN | PT-BR picker switched to PT-BR and the terminal text in Portuguese),\n`ide-composer.png` (1440x900, with an attached
image, a pasted path and the Queue tab) and `ide-mobile.png` (390x844 at 2x) are
captured with headless Chrome over CDP, against a debug `mercury server` and
`mercury ide` started in a fully isolated environment: temporary `HOME`, `XDG_*`,
`CLAUDE_CONFIG_DIR` and `CODEX_HOME`, no `HERMES_HOME`, a short temporary socket
path and no real provider. The setup follows
`src/ide/static/test/browser-smoke.mjs`: workspaces named `acme-api`,
`billing-web`, `docs-site`, `infra-tools`, `mobile-app` and `data-pipeline` are
created over the local socket and put into the three attention states with
synthetic agent hooks. Their text comes from `cat` of a file, not from an agent, in English for the
main shots.
The temporary directory prefix is rewritten to `/workspace` in the DOM before
capture. The image uploaded in the composer is a 1x1 PNG. No agent, model or
account is invoked, and the PNGs were checked by OCR for personal names, home
paths and tokens. To regenerate (after `cargo build`): `node scripts/capture_ide_screens.mjs`.
