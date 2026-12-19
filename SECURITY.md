# Security

For a suspected vulnerability, contact the maintainer privately at
**tomelinfelipe@live.com**. Include the affected revision, impact and a minimal
reproduction using fictional data. Do not include live credentials or an entire
vault/transcript. Avoid disclosing exploitable details in a public issue before
the maintainer has had a chance to investigate.

Mercury is currently a source preview. There is no separate supported release
branch or security-response SLA. Fixes are developed on `main`.

Normal bug reports can use the repository's issue tracker. See
[CONTRIBUTING.md](CONTRIBUTING.md) for reproducible reports.

## Clipboard writes from pane output

Programs running inside a pane can emit OSC 52 requests to replace the client's
clipboard. Mercury drops these requests by default. This does not disable copy
commands initiated by the user inside Mercury.

To opt in, set the following in the Mercury config and restart or reload it:

```toml
[terminal]
allow_osc52 = true
```

This authorizes **all panes, including background panes**, to write to the
foreground client's clipboard. Enable it only when you trust the programs and
content displayed in every pane; it is not a per-pane permission or a user
confirmation dialog. Clipboard reads remain unsupported.
