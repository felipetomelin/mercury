<p align="center">
  <img src="assets/mercury/hero.svg" alt="Mercury: Know which agent is waiting. Wordmark and m glyph on a dark graphite background." width="100%" />
</p>

<p align="center">
  <strong>Know which agent is waiting.</strong><br />
  A terminal workspace for Claude Code and Codex: persistent sessions, account usage, guided scheduling, and local Markdown knowledge.
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> · <a href="#what-you-can-do">Features</a> ·
  <a href="#in-the-terminal">Screenshots</a> · <a href="#documentation">Docs</a> ·
  <a href="README.pt-BR.md">Português</a>
</p>

<p align="center">
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/built_with-Rust-dea584?style=flat-square" alt="Built with Rust" /></a>
  <a href="#project-status"><img src="https://img.shields.io/badge/status-source_preview-7dd3fc?style=flat-square" alt="Source preview" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache_2.0-a5f3d4?style=flat-square" alt="Apache 2.0 license" /></a>
</p>

Mercury is a terminal workspace for Claude Code and Codex. Sessions keep
running when you detach. The sidebar sorts them by attention: the ones waiting
on you first, the ones that finished and you have not opened next, the ones
still working last. Usage, scheduling and local Markdown knowledge sit in the
same window, and a local web IDE shows the same list.

## In the terminal

### See account limits at a glance

<img src="assets/mercury/usage.png" alt="Mercury Usage tab showing Claude Enterprise, Codex Business, remaining quota, cache and local activity" width="100%" />

Account limits are separate from local token and cost history. When a provider
does not report a quota, Mercury explains that instead of inventing a number.

### Schedule work without writing cron expressions

<img src="assets/mercury/crons.png" alt="Mercury scheduling form with a weekday preset, explicit timezone, next occurrence, executor and review controls" width="100%" />

Choose a schedule and executor, check the timezone and next run, then review
before saving. Edit, pause, run now, and delete are available in the interface.

<sub>Images use the actual Mercury renderer with fictional demo data. The current
interface includes Portuguese labels. See <a href="assets/mercury/README.md">asset sources and regeneration</a>.</sub>

## What you can do

| Capability | In practice |
| --- | --- |
| **Persistent workspaces** | Keep agent terminals running while the client is detached; organize work with tabs and panes. |
| **Connected-account usage** | Read Codex and Claude account metadata, available limits, resets and the age of each reading. |
| **Guided scheduling** | Pick weekdays, daily/monthly schedules, intervals or a one-time run; advanced cron expressions remain available. |
| **Agent routing** | Apply routing rules to Codex/Claude tasks and inspect the selection before submitting work. |
| **Markdown memory + GraphRAG** | Index an Obsidian-compatible vault, retrieve source passages, and generate cited answers with opt-in model access. |
| **History and Learn** | Find past conversations; keep managed memory current, with backups, an audit trail and undo. |

## Quick start

### 1. Install the prerequisites

- [Rust through rustup](https://rustup.rs/). The toolchain is pinned in [`rust-toolchain.toml`](rust-toolchain.toml).
- [Zig 0.16.0](https://ziglang.org/download/) on `PATH`, or set `ZIG` to its executable. Mercury uses the vendored Ghostty terminal library.
- Codex CLI and/or Claude Code, installed and authenticated separately.

### 2. Install and open Mercury

```sh
git clone https://github.com/felipetomelin/mercury.git
cd mercury
bash scripts/install-local.sh
mercury config check
mercury
```

The installer builds from source and adds the command under `~/.local/bin`,
without `sudo`. Once that directory is on your `PATH`, run **`mercury` from any
directory**. If needed, the installer prints the exact PATH setup command.

Already using a debug build? Install with `--profile dev` to keep your
`mercury-dev` configuration, sessions and local memory. Release uses separate
`mercury` data. See [installation, updating and removal](docs/dev/local-install.md).
Prebuilt releases, package-manager installation and the Mercury update feed
are not published yet.

### 3. Explore the workspace

Click **usage**, **crons**, **history**, **learn** or **knowledge** in the tab bar.
In the default keymap, `Ctrl+B` then `u` opens Usage and `Ctrl+B` then `Shift+C`
opens Crons. Use `a` to create a schedule, `e` to edit and `d` to delete it.

With Mercury running, a second terminal can inspect its state:

```sh
mercury status
mercury cron list
mercury cron doctor
mercury knowledge status --json
```

## Bring your notes into the workflow

Mercury reads Markdown files directly, including Obsidian-style links. Obsidian
does not need to be running. Start with local indexing in your Mercury config:

```toml
[knowledge]
enabled = true
vault = "/absolute/path/to/your/vault"
allow_external = false
```

After reloading the config:

```sh
mercury server reload-config
mercury knowledge index --json
mercury knowledge search --query "deployment decisions" --json
```

Text search and explicit links stay local. Graph extraction, model-assisted search
and generated answers use your authenticated Codex/Claude CLIs only after explicit
configuration of external access. Responses carry source references; inferred
relations remain distinct from reviewed decisions.

With external processing configured, completed tasks in registered main agent
sessions produce immutable checkpoints, even while the chat stays open. Learn
updates managed memory and Knowledge publishes proposed notes independently.
Notes are indexed locally and included in GraphRAG automatically. A background
monitor picks up vault edits; durable queues, retries and a daily call limit
control automatic work. Explicit `enabled = false` settings remain respected.

→ [Continuous learning and automation](docs/knowledge/continuous-learning.md)
→ [Knowledge and GraphRAG setup](docs/knowledge/README.md)

## Conversation restore

Mercury resumes saved agent conversations by default and prepares installed
Claude/Codex session hooks at server startup. Missing saved identities produce
a recovery warning. Automatic setup and native resume can be disabled separately;
explicit integration uninstalls are remembered.

→ [Automatic conversation restore](docs/dev/automatic-session-resume.md)

## Project status

An independent project under active development, based on
[herdr v0.9.3](https://github.com/herdrdev/herdr/tree/v0.9.3).

| Platform | Current status |
| --- | --- |
| **macOS** | Local development and validation environment. |
| **Linux** | Build paths exist; needs platform-specific qualification. |
| **Windows** | Experimental; local Knowledge storage currently requires Unix permissions. |

Detach preserves running processes while the server remains alive. Server/machine
restart can restore saved layout/session state; it does not preserve the original
processes. Provider limits depend on what each account and CLI exposes. Learn and
Knowledge are enabled by default; external model processing requires explicit
configuration. See [continuous learning](docs/knowledge/continuous-learning.md) and
the [Usage/Cron validation report](docs/dev/usage-cron-009-review.md)
for the tested scope and known limits.

## Documentation

- [Usage, scheduling and memory guide](docs/dev/usage-cron-guide.md)
- [Knowledge / Obsidian / GraphRAG](docs/knowledge/README.md)
- [Development and advanced local operation](DEVELOPMENT.md)
- [API schema](docs/next/api/mercury-api.schema.json)
- [Plan and implementation history](PLAN.md)
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

## Credits and license

Mercury builds on herdr and the work of its contributors. Terminal rendering uses
Ghostty components; vendored dependencies retain their notices and licenses.
Mercury adds account usage, routing, guided scheduling, history, local knowledge
and managed continuous-learning workflows to this foundation.

[Apache License 2.0](LICENSE) · [Attribution and modifications](NOTICE)
