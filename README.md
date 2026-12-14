<p align="center">
  <img src="assets/mercury/hero.svg" alt="Mercury: Know which agent is waiting. Wordmark and m glyph on a dark graphite background." width="100%" />
</p>

<p align="center">
  <strong>Know which agent is waiting.</strong><br />
  A terminal workspace and local web IDE for Claude Code and Codex: sessions sorted by attention, persistent terminals, account usage, guided scheduling and local Markdown knowledge.
</p>

<p align="center">
  <a href="#screenshots">Screenshots</a> · <a href="#languages">Languages</a> ·
  <a href="#install">Install</a> · <a href="#requirements-and-platforms">Requirements</a> ·
  <a href="#status">Status</a> ·
  <a href="#documentation">Docs</a> · <a href="README.pt-BR.md">Português</a>
</p>

<p align="center">
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/built_with-Rust-dea584?style=flat-square" alt="Built with Rust" /></a>
  <a href="#status"><img src="https://img.shields.io/badge/version-0.10.0-7dd3fc?style=flat-square" alt="Version 0.10.0" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache_2.0-a5f3d4?style=flat-square" alt="Apache 2.0 license" /></a>
</p>

## What it is

Mercury runs Claude Code and Codex sessions in one terminal workspace. Sessions
keep running when you detach. The session list is sorted by attention: the ones
waiting on you first (`×`), then the ones that finished and you have not opened
(`✓`), then the ones still working (`◐`). A local web IDE (`mercury ide`) shows
the same list, with the agent output, a composer and a message queue. Usage,
scheduling and Markdown knowledge live in the same window.

## Screenshots

All images use fictional demo data (projects such as `acme-api` and
`billing-web`) and an isolated, synthetic setup. The interface is shown in
English, its default. Two PT-BR variants follow the English ones (see
[Languages](#languages)). See [how they were generated](assets/mercury/README.md).

### Web IDE

<img src="assets/mercury/ide-desktop.png" alt="Mercury web IDE on desktop: sessions grouped by urgency on the left, the selected agent output in the middle and agent details on the right" width="100%" />

Three columns: sessions by urgency, the selected agent's recent output, and its
details. Opening a session marks its completion as seen, in the IDE and in the
terminal alike.

<img src="assets/mercury/ide-composer.png" alt="Mercury web IDE composer with an attached image, a pasted file path and the message queue tab" width="100%" />

The composer takes attachments (images up to 16 MiB, 20 per message) and pasted
paths. The **Queue** tab lists messages you explicitly queued for a session,
with pause, resume and cancel.

<img src="assets/mercury/ide-mobile.png" alt="Mercury web IDE on a phone-sized screen showing the session list grouped by urgency" width="320" />

The same list works on a narrow screen.

The IDE also runs in Portuguese (PT-BR), chosen with the EN | PT-BR picker in the
header:

<img src="assets/mercury/ide-desktop-pt-br.png" alt="Mercury web IDE in Portuguese (PT-BR), with the EN | PT-BR language picker in the header" width="100%" />

### Terminal

<img src="assets/mercury/attention.png" alt="Mercury terminal sidebar with sessions sorted by attention: one needing you, one finished and unseen, two working" width="100%" />

The sidebar header counts each state, and the list follows the same order.

<img src="assets/mercury/usage.png" alt="Mercury Usage tab showing Claude Enterprise, Codex Business, remaining quota, cache and local activity" width="100%" />

Account limits are separate from local token and cost history. When a provider
does not report a quota, Mercury says so instead of inventing a number.

<img src="assets/mercury/usage-pt-br.png" alt="Mercury Usage tab in Portuguese (PT-BR)" width="100%" />

The same tab with the optional PT-BR interface.

<img src="assets/mercury/crons.png" alt="Mercury scheduling form with a weekday preset, explicit timezone, next occurrence, executor and review controls" width="100%" />

Choose a schedule and executor, check the timezone and next run, then review
before saving.

## Languages

The interface is in English by default. PT-BR is supported as an option:

- **Terminal UI and CLI:** set `[ui] language = "pt-BR"` in the config, or use
  the `language` tab in the settings. `mercury config language` prints the
  effective language.
- **Web IDE:** use the EN | PT-BR picker in the header, or open the URL with
  `?lang=pt-BR`.

A config written before this option existed has no `[ui]` section and now shows
English. Details are in [Interface language](docs/dev/i18n.md).

## Install

Prebuilt binaries, Homebrew, npm and a one-line installer are **coming soon,
after the 0.10.0 release is published**. Today the release exists only as a
draft, so `brew install` and `npm install` do not work yet. What works now is
building from source:

```sh
git clone https://github.com/felipetomelin/mercury.git
cd mercury
bash scripts/install-local.sh
mercury --version
mercury config check
mercury
```

The installer builds a locked release binary and links it at
`~/.local/bin/mercury`, without `sudo`. The first build takes several minutes.
Put `~/.local/bin` on your `PATH` (the installer prints the exact line).
Updating, custom prefixes, keeping a debug setup and uninstalling are in
[installation, updating and removal](docs/dev/local-install.md). The planned
release flow is in the [release pipeline notes](docs/dev/release.md).

Then open the web IDE in a second terminal, with the server running:

```sh
mercury ide --open
```

It listens on `127.0.0.1` only and prints a URL with a session token.

## Requirements and platforms

- Claude Code and/or Codex CLI, installed and authenticated separately.
- To build: [Rust through rustup](https://rustup.rs/) (toolchain pinned in
  [`rust-toolchain.toml`](rust-toolchain.toml)) and
  [Zig 0.16.0](https://ziglang.org/download/) on `PATH` (or `ZIG` set).

| Platform | Status |
| --- | --- |
| macOS (Apple silicon, Intel) | Release targets. Validated locally on Apple silicon. |
| Linux (x86_64, aarch64) | Release targets. Not yet exercised on real hardware. |
| Windows | Not supported for now. |

## Status

Version 0.10.0, the first one to be published. Open source under Apache 2.0.
The macOS binary is **not signed or notarized**, so Gatekeeper will warn about a
downloaded binary. Building from source avoids that.

Voice dictation is experimental, off by default and available only in the
terminal UI on macOS. It is not part of the web IDE.

Detach keeps processes running while the server is alive. Restarting the server
or the machine can restore saved layout and session state, but not the original
processes. Provider limits depend on what each account and CLI exposes. Learn and
Knowledge use external models only after explicit configuration.

## Documentation

- [Usage, scheduling and memory guide](docs/dev/usage-cron-guide.md)
- [Knowledge / Obsidian / GraphRAG](docs/knowledge/README.md) and [continuous learning](docs/knowledge/continuous-learning.md)
- [Automatic conversation restore](docs/dev/automatic-session-resume.md)
- [Local installation](docs/dev/local-install.md) · [Release pipeline](docs/dev/release.md)
- [Web IDE tests](src/ide/static/test/README.md)
- [Development and advanced local operation](DEVELOPMENT.md)
- [API schema](docs/next/api/mercury-api.schema.json)
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

## Credits and license

Mercury is an independent project based on
[herdr v0.9.3](https://github.com/herdrdev/herdr/tree/v0.9.3) and the work of
its contributors. Terminal rendering uses Ghostty components; vendored
dependencies keep their notices and licenses. Mercury adds the attention-sorted
session list, the web IDE, account usage, routing, guided scheduling, history,
local knowledge and managed continuous learning on top of that foundation.

[Apache License 2.0](LICENSE) · [Attribution and modifications](NOTICE)
