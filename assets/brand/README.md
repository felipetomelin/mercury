# Mercury brand assets

Identity: direction C (interface and icons) with palette A, dark by default and
light as the secondary theme. Tagline: "Know which agent is waiting."
(pt-BR: "Saiba qual agente está esperando."). Color tokens: dark bg #0C161F,
panel #12222B, text #E1F0EE, accent #2ACBB1, need #EF7980, work #EFC16D,
done #73B4E8; light bg #F6F8F7, text #0F1D26, accent #096A5D, need #B3262F,
work #7A5200, done #1F5FA8.

## Files

| File | Use |
|---|---|
| `mark.svg` | the m glyph on dark backgrounds |
| `mark-on-light.svg` | the m glyph on light backgrounds |
| `mark-mono.svg` | one color, uses `currentColor` |
| `mark-16.svg`, `mark-32.svg` (+ `-on-light`) | pixel-grid versions for small sizes |
| `wordmark.svg`, `wordmark-on-light.svg` | glyph plus the word "mercury", letters as outlines |
| `icon.svg` | app icon: dark tile with the glyph (1024 px) |
| `icon-16.svg`, `icon-32.svg` | app icon, pixel-grid versions |
| `state-need.svg`, `state-work.svg`, `state-done.svg` (+ `-on-light`) | attention states: x needs you, half circle works alone, check finished and not seen |

State rule: always shape plus word plus color. Never color alone.

## Minimum sizes

- Use `mark-16.svg` or `mark-32.svg` (not `mark.svg`) below 24 px.
- App icon: use `icon-16.svg` at 16 px and `icon-32.svg` at 32 px; `icon.svg` from 64 px.

## Fonts and the OFL

The wordmark and the hero use outlines of IBM Plex Mono (SemiBold for the
word, Regular for the line of text), converted to paths, so no font needs to
be installed. IBM Plex is licensed under the SIL Open Font License 1.1 with
the Reserved Font Name "Plex"; the full text is in `OFL-IBM-Plex.txt` and the
attribution is in the repository NOTICE. Do not ship a modified font named
"Plex". No font files are redistributed here. The local web IDE asks for
"IBM Plex Mono" and falls back to `ui-monospace, Menlo, monospace`; it does
not embed the font.
