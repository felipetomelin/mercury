//! Deterministic post-processing of dictated pt-BR text.
//!
//! Whisper writes spoken symbols as words ("barra", "ponto", "traço traço").
//! `spoken_symbols_to_text` turns them into the symbol they name, but only
//! where the surrounding words look like a command, path, URL, version or
//! identifier. It is pure: same input, same output, no I/O.
//!
//! # Conservative heuristic
//!
//! A *segment* is a word made of letters, digits, `_` or `-` that is not a
//! keyword and not a *lead-in* word (articles, prepositions, common verbs and
//! nouns such as "arquivo" or "endpoint"; see `LEAD_IN`). A keyword converts
//! only when its neighbours fit one of these shapes, otherwise the words stay:
//!
//! - `barra` -> `/` between two segments (`src barra api`), after a `:`
//!   (`https dois pontos barra barra`), or leading (`barra etc barra hosts`)
//!   when a second `barra`/extension follows, so "na barra de rolagem" and
//!   "na barra principal" stay as written.
//! - `ponto` -> `.` before a known file extension or TLD (`main ponto py`),
//!   between digits (`2 ponto 1`), inside an already converted path, as `./`
//!   and `../` prefixes, and before a known dotfile name (`ponto gitignore`).
//!   "ponto de vista" and "ponto final" are never touched.
//! - `traço`/`traco`/`hífen` twice -> `--flag`; once -> `-x` before a single letter
//!   after a command word (`up traço d`), or a joiner inside a flag or path
//!   (`--save traço dev`, `001 traço voice`).
//! - `underscore`/`underline` -> `_` between two segments.
//! - `arroba` -> `@` only for scopes (`arroba types barra node`) and e-mails
//!   (`dev arroba exemplo ponto com`).
//! - `dois pontos` -> `:` after a conventional-commit type (`fix`, `feat`...),
//!   after a URL scheme before `//`, and between `localhost`/a domain and a
//!   port.
//! - `camel|snake|pascal|kebab case <words>` builds the identifier from the
//!   following words, up to the first lead-in word, punctuation or six words.
//!
//! Commas the recognizer puts between spoken tokens (`status, traço, traço`)
//! are dropped when they would split a converted token.
//!
//! Whitespace, Unicode letters and punctuation are kept as they were; a line
//! break never joins words. Only ASCII symbols are inserted, never control
//! characters. If the input already has a control character (other than
//! `\n`, `\r`, `\t`) it is returned unchanged, so the caller's own validation
//! still sees exactly what the recognizer produced.

#![allow(dead_code)] // No product call site until dictation is explicitly enabled.

/// Words that are never path/identifier segments.
const LEAD_IN: &[&str] = &[
    "a",
    "o",
    "as",
    "os",
    "um",
    "uma",
    "uns",
    "umas",
    "de",
    "do",
    "da",
    "dos",
    "das",
    "em",
    "no",
    "na",
    "nos",
    "nas",
    "por",
    "pelo",
    "pela",
    "para",
    "pra",
    "com",
    "sem",
    "sobre",
    "entre",
    "até",
    "ate",
    "e",
    "ou",
    "mas",
    "que",
    "se",
    "é",
    "eu",
    "ele",
    "ela",
    "isso",
    "esse",
    "essa",
    "este",
    "esta",
    "aquele",
    "seu",
    "sua",
    "meu",
    "minha",
    "ao",
    "à",
    "como",
    "quando",
    "onde",
    "vale",
    "deve",
    "faz",
    "fez",
    "retorna",
    "está",
    "são",
    "foi",
    "ser",
    "ter",
    "já",
    "não",
    "sim",
    "mais",
    "menos",
    "muito",
    "também",
    "só",
    "abra",
    "abrir",
    "rode",
    "rodar",
    "execute",
    "leia",
    "ler",
    "edite",
    "use",
    "usar",
    "crie",
    "criar",
    "vá",
    "va",
    "cd",
    "apague",
    "mostre",
    "mude",
    "troque",
    "renomeie",
    "corrija",
    "explique",
    "adicione",
    "faça",
    "suba",
    "instale",
    "escreva",
    "refatore",
    "arquivo",
    "pasta",
    "diretório",
    "diretorio",
    "caminho",
    "endpoint",
    "rota",
    "url",
    "link",
    "site",
    "domínio",
    "porta",
    "linha",
    "versão",
    "número",
];

const EXTENSIONS: &[&str] = &[
    "md", "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "json", "yaml", "yml", "toml", "txt", "sh",
    "py", "rb", "go", "java", "kt", "swift", "cpp", "hpp", "css", "scss", "html", "htm", "xml",
    "lock", "log", "env", "cfg", "ini", "sql", "csv", "svg", "png", "jpg", "gif", "pdf", "zip",
    "tar", "gz", "lib", "spec", "test", "com", "org", "net", "io", "dev", "br", "app", "ai",
];

const DOTFILES: &[&str] = &[
    "gitignore",
    "gitattributes",
    "gitkeep",
    "env",
    "github",
    "vscode",
    "npmrc",
    "dockerignore",
    "editorconfig",
    "bashrc",
    "zshrc",
    "prettierrc",
    "eslintrc",
];

const COMMIT_TYPES: &[&str] = &[
    "feat", "fix", "docs", "chore", "refactor", "test", "perf", "build", "ci", "style", "revert",
];

const SCHEMES: &[&str] = &["http", "https", "ssh", "ftp", "file", "git"];

#[derive(Clone, Copy, PartialEq)]
enum Kw {
    Slash,
    Dot,
    Dash,
    Underscore,
    At,
    Colon, // "dois pontos": spans two tokens
}

struct Tok<'a> {
    ws: &'a str,
    core: &'a str,
    trail: &'a str,
}

struct Out {
    ws: String,
    text: String,
    trail: String,
    /// Lead-in word or unconverted keyword: never glued to.
    lead: bool,
    /// Contains a converted symbol.
    chain: bool,
    /// The next token, if adjacent, must be glued on.
    open: bool,
}

fn tokenize(input: &str) -> (Vec<Tok<'_>>, &str) {
    let mut toks = Vec::new();
    let mut ws_start = 0;
    let mut word_start: Option<usize> = None;
    for (i, c) in input.char_indices() {
        if c.is_whitespace() {
            if let Some(s) = word_start.take() {
                toks.push(split_word(&input[ws_start..s], &input[s..i]));
                ws_start = i;
            }
        } else if word_start.is_none() {
            word_start = Some(i);
        }
    }
    if let Some(s) = word_start {
        toks.push(split_word(&input[ws_start..s], &input[s..]));
        return (toks, "");
    }
    (toks, &input[ws_start..])
}

fn split_word<'a>(ws: &'a str, word: &'a str) -> Tok<'a> {
    let core = word.trim_end_matches([',', '.', ';', ':', '!', '?']);
    if core.is_empty() {
        return Tok {
            ws,
            core: word,
            trail: "",
        };
    }
    Tok {
        ws,
        core,
        trail: &word[core.len()..],
    }
}

fn link_ok(trail: &str) -> bool {
    trail.chars().all(|c| c == ',' || c == ';')
}

fn is_lead(lc: &str) -> bool {
    LEAD_IN.contains(&lc)
}

fn word_chars(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

fn pathish(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '@'))
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

fn single_letter(s: &str) -> bool {
    s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic()
}

fn capitalize(w: &str) -> String {
    let mut cs = w.chars();
    match cs.next() {
        Some(f) => f
            .to_uppercase()
            .chain(cs.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
}

struct Ctx<'a> {
    t: Vec<Tok<'a>>,
}

impl Ctx<'_> {
    fn lc(&self, i: usize) -> String {
        self.t
            .get(i)
            .map(|t| t.core.to_lowercase())
            .unwrap_or_default()
    }

    /// Keyword at `i` and how many tokens it spans.
    fn kw(&self, i: usize) -> Option<(Kw, usize)> {
        let t = self.t.get(i)?;
        if !link_ok(t.trail) {
            return None;
        }
        let k = match self.lc(i).as_str() {
            "barra" => Kw::Slash,
            "ponto" => Kw::Dot,
            "traço" | "traco" | "hífen" | "hifen" => Kw::Dash,
            "underscore" | "underline" => Kw::Underscore,
            "arroba" => Kw::At,
            "dois"
                if self.lc(i + 1) == "pontos"
                    && self.t.get(i + 1).is_some_and(|n| link_ok(n.trail))
                    && self.adj(i + 1) =>
            {
                return Some((Kw::Colon, 2));
            }
            _ => return None,
        };
        Some((k, 1))
    }

    fn is_kw(&self, i: usize, k: Kw) -> bool {
        self.kw(i).is_some_and(|(kk, _)| kk == k)
    }

    /// No line break between token `i-1` and `i`.
    fn adj(&self, i: usize) -> bool {
        i > 0 && self.t.get(i).is_some_and(|t| !t.ws.contains('\n'))
    }

    /// Token `i` is adjacent to `i-1` and `i-1` allows joining (no sentence punctuation).
    fn linked(&self, i: usize) -> bool {
        i > 0 && self.adj(i) && link_ok(self.t[i - 1].trail)
    }

    /// Word usable as a segment: not keyword, not lead-in.
    fn seg(&self, i: usize) -> bool {
        self.t
            .get(i)
            .is_some_and(|t| word_chars(t.core) && self.kw(i).is_none() && !is_lead(&self.lc(i)))
    }

    /// Word usable once flag context is established (lead-in allowed: `--no-verify`).
    fn word_ok(&self, i: usize) -> bool {
        self.t
            .get(i)
            .is_some_and(|t| word_chars(t.core) && self.kw(i).is_none())
    }

    fn ext(&self, i: usize) -> bool {
        self.t
            .get(i)
            .is_some_and(|t| EXTENSIONS.contains(&self.lc(i).as_str()) && !t.core.is_empty())
    }
}

fn attachable(c: &Ctx, out: &[Out], i: usize) -> bool {
    out.last().is_some_and(|l| {
        c.linked(i)
            && !l.lead
            && !l.open
            && pathish(&l.text)
            && l.text
                .chars()
                .last()
                .is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
    })
}

fn glue(out: &mut [Out], sym: &str, open: bool) {
    let l = out.last_mut().expect("glue needs a previous token");
    l.trail.clear();
    l.text.push_str(sym);
    l.chain = true;
    l.open = open;
}

fn push_sym(out: &mut Vec<Out>, ws: &str, sym: &str) {
    // The recognizer often puts commas between spoken tokens ("status, traço, traço").
    if let Some(l) = out.last_mut().filter(|l| l.trail == ",") {
        l.trail.clear();
    }
    out.push(Out {
        ws: ws.to_string(),
        text: sym.to_string(),
        trail: String::new(),
        lead: false,
        chain: true,
        open: true,
    });
}

fn identifier(c: &Ctx, i: usize) -> Option<(Out, usize)> {
    let style = c.lc(i);
    if !matches!(style.as_str(), "camel" | "snake" | "pascal" | "kebab")
        || !c.t[i].trail.is_empty()
        || c.lc(i + 1) != "case"
        || !c.adj(i + 1)
        || !link_ok(c.t[i + 1].trail)
    {
        return None;
    }
    let mut j = i + 2;
    let mut words = Vec::new();
    let mut last_trail = "";
    while j < c.t.len() && words.len() < 6 && c.adj(j) {
        let t = &c.t[j];
        let lc = t.core.to_lowercase();
        if t.core.is_empty()
            || !t.core.chars().all(|ch| ch.is_ascii_alphanumeric())
            || is_lead(&lc)
            || c.kw(j).is_some()
        {
            break;
        }
        words.push(lc);
        last_trail = t.trail;
        j += 1;
        if !t.trail.is_empty() {
            break;
        }
    }
    if words.is_empty() {
        return None;
    }
    let text = match style.as_str() {
        "camel" => words
            .iter()
            .enumerate()
            .map(|(n, w)| if n == 0 { w.clone() } else { capitalize(w) })
            .collect::<String>(),
        "pascal" => words.iter().map(|w| capitalize(w)).collect(),
        "snake" => words.join("_"),
        _ => words.join("-"),
    };
    let out = Out {
        ws: c.t[i].ws.to_string(),
        text,
        trail: last_trail.to_string(),
        lead: false,
        chain: false,
        open: false,
    };
    Some((out, j - i))
}

/// Tries to convert the keyword at `i`; returns tokens consumed on success.
fn convert(c: &Ctx, out: &mut Vec<Out>, i: usize) -> Option<usize> {
    let (kw, span) = c.kw(i)?;
    let n = i + span; // first token after the keyword
    let ws = c.t[i].ws;
    let att = attachable(c, out, i);
    let after_open = out.last().is_some_and(|l| l.open) && c.adj(i);
    let at_start = out.last().is_none_or(|l| l.lead);
    let next_linked = c.linked(n);
    match kw {
        Kw::Slash => {
            if after_open
                && out.last().is_some_and(|l| l.text.ends_with(':'))
                && c.is_kw(n, Kw::Slash)
                && next_linked
            {
                glue(out, "/", true);
                return Some(1);
            }
            if (att || after_open) && c.seg(n) && next_linked {
                glue(out, "/", true);
                return Some(1);
            }
            let second = c.is_kw(n + 1, Kw::Slash) && c.linked(n + 1)
                || c.is_kw(n + 1, Kw::Dot) && c.linked(n + 1) && c.ext(n + 2) && c.linked(n + 2);
            if at_start && c.seg(n) && next_linked && second {
                push_sym(out, ws, "/");
                return Some(1);
            }
            None
        }
        Kw::Dot => {
            let (dots, bar) = if c.is_kw(n, Kw::Dot) && c.linked(n) {
                (2, n + 1)
            } else {
                (1, n)
            };
            if at_start
                && c.is_kw(bar, Kw::Slash)
                && c.linked(bar)
                && c.seg(bar + 1)
                && c.linked(bar + 1)
            {
                push_sym(out, ws, if dots == 2 { "../" } else { "./" });
                return Some(dots + 1);
            }
            if att && c.t.get(n).is_some() && next_linked {
                let last = out.last().expect("attachable");
                let digits = last.text.starts_with(|ch: char| ch.is_ascii_digit())
                    && last.text.chars().all(|ch| ch.is_ascii_digit() || ch == '.');
                if (digits && all_digits(c.t[n].core)) || c.ext(n) || (last.chain && c.seg(n)) {
                    glue(out, ".", true);
                    return Some(1);
                }
            }
            if at_start
                && next_linked
                && DOTFILES.contains(&c.lc(n).as_str())
                && word_chars(c.t[n].core)
            {
                push_sym(out, ws, ".");
                return Some(1);
            }
            None
        }
        Kw::Dash => {
            if c.is_kw(n, Kw::Dash) && c.linked(n) && c.word_ok(n + 1) && c.linked(n + 1) {
                push_sym(out, ws, "--");
                return Some(2);
            }
            if !(next_linked && c.word_ok(n)) {
                return None;
            }
            let short = single_letter(c.t[n].core);
            if att {
                let l = out.last().expect("attachable");
                if l.text.starts_with('-') {
                    if short {
                        push_sym(out, ws, "-");
                    } else {
                        glue(out, "-", true);
                    }
                    return Some(1);
                }
                if l.chain {
                    glue(out, "-", true);
                    return Some(1);
                }
                if short {
                    push_sym(out, ws, "-");
                    return Some(1);
                }
            }
            None
        }
        Kw::Underscore => {
            if att && c.seg(n) && next_linked {
                glue(out, "_", true);
                return Some(1);
            }
            None
        }
        Kw::At => {
            if !(c.seg(n) && next_linked) {
                return None;
            }
            if c.is_kw(n + 1, Kw::Slash) && c.linked(n + 1) {
                push_sym(out, ws, "@");
                return Some(1);
            }
            if att && c.is_kw(n + 1, Kw::Dot) && c.linked(n + 1) && c.ext(n + 2) && c.linked(n + 2)
            {
                glue(out, "@", true);
                return Some(1);
            }
            None
        }
        Kw::Colon => {
            if !att {
                return None;
            }
            let last = out.last().expect("attachable");
            let word = last.text.to_lowercase();
            if SCHEMES.contains(&word.as_str())
                && c.is_kw(n, Kw::Slash)
                && c.linked(n)
                && c.is_kw(n + 1, Kw::Slash)
                && c.linked(n + 1)
            {
                glue(out, ":", true);
                return Some(2);
            }
            if (word == "localhost" || last.text.contains('.'))
                && next_linked
                && all_digits(c.t[n].core)
            {
                glue(out, ":", true);
                return Some(2);
            }
            if COMMIT_TYPES.contains(&word.as_str()) && next_linked && c.t.get(n).is_some() {
                let l = out.last_mut().expect("attachable");
                l.trail = ":".to_string();
                l.lead = true;
                return Some(2);
            }
            None
        }
    }
}

/// Converts spoken symbols ("barra", "ponto", "traço traço", ...) to symbols.
/// See the module docs for the exact, conservative rules.
pub(crate) fn spoken_symbols_to_text(input: &str) -> String {
    if input
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return input.to_string();
    }
    let (toks, tail_ws) = tokenize(input);
    let c = Ctx { t: toks };
    let mut out: Vec<Out> = Vec::with_capacity(c.t.len());
    let mut i = 0;
    while i < c.t.len() {
        if let Some((o, used)) = identifier(&c, i) {
            out.push(o);
            i += used;
            continue;
        }
        if c.kw(i).is_some() {
            if let Some(used) = convert(&c, &mut out, i) {
                i += used;
                continue;
            }
            let t = &c.t[i];
            out.push(Out {
                ws: t.ws.to_string(),
                text: t.core.to_string(),
                trail: t.trail.to_string(),
                lead: true,
                chain: false,
                open: false,
            });
            i += 1;
            continue;
        }
        let t = &c.t[i];
        match out.last_mut() {
            Some(l) if l.open && c.adj(i) => {
                l.text.push_str(t.core);
                l.trail = t.trail.to_string();
                l.open = false;
            }
            _ => out.push(Out {
                ws: t.ws.to_string(),
                text: t.core.to_string(),
                trail: t.trail.to_string(),
                lead: is_lead(&c.lc(i)),
                chain: false,
                open: false,
            }),
        }
        i += 1;
    }
    let mut s = String::with_capacity(input.len());
    for o in &out {
        s.push_str(&o.ws);
        s.push_str(&o.text);
        s.push_str(&o.trail);
    }
    s.push_str(tail_ws);
    s
}

#[cfg(test)]
#[path = "transcript_text_tests.rs"]
mod tests;
