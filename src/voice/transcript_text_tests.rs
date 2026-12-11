use super::spoken_symbols_to_text as conv;

fn check(cases: &[(&str, &str)]) {
    for (input, want) in cases {
        let got = conv(input);
        assert_eq!(&got, want, "input: {input:?}");
        assert_eq!(&conv(&got), want, "not idempotent for: {input:?}");
    }
}

#[test]
fn converts_flags_in_commands() {
    check(&[
        (
            "rode git status traço traço short e me mostre o resultado",
            "rode git status --short e me mostre o resultado",
        ),
        (
            "rode git diff traço traço staged e resuma as mudanças",
            "rode git diff --staged e resuma as mudanças",
        ),
        (
            "instale as dependências com npm install traço traço save traço dev typescript",
            "instale as dependências com npm install --save-dev typescript",
        ),
        (
            "rode git log traço traço oneline traço n 10",
            "rode git log --oneline -n 10",
        ),
        (
            "rode cargo clippy traço traço all traço targets e corrija os warnings",
            "rode cargo clippy --all-targets e corrija os warnings",
        ),
        (
            "rode docker compose up traço d e verifique os logs",
            "rode docker compose up -d e verifique os logs",
        ),
        (
            "rode pytest traço k test underscore login e mostre a saída",
            "rode pytest -k test_login e mostre a saída",
        ),
        ("Git status Hífen Hífen short.", "Git status --short."),
        // Whisper often drops the cedilla and inserts commas between spoken tokens.
        (
            "Rode git status, traco, traco, short.",
            "Rode git status --short.",
        ),
        (
            "npm install, traço, traço, save, traço, dev",
            "npm install --save-dev",
        ),
    ]);
}

#[test]
fn converts_paths_and_files() {
    check(&[
        (
            "abra o arquivo src barra api barra client ponto ts",
            "abra o arquivo src/api/client.ts",
        ),
        (
            "adicione um teste em crates barra core barra src barra parser ponto rs",
            "adicione um teste em crates/core/src/parser.rs",
        ),
        (
            "abra docs barra specs barra 001 traço voice ponto md",
            "abra docs/specs/001-voice.md",
        ),
        (
            "abra tests barra e2e barra login ponto spec ponto ts",
            "abra tests/e2e/login.spec.ts",
        ),
        (
            "crie uma branch chamada feature barra voice traço input",
            "crie uma branch chamada feature/voice-input",
        ),
        (
            "o endpoint barra v1 barra users barra id retorna 404",
            "o endpoint /v1/users/id retorna 404",
        ),
        ("leia o README ponto md agora", "leia o README.md agora"),
        (
            "corrija main ponto py na linha 42",
            "corrija main.py na linha 42",
        ),
        (
            "refatore UserProfile ponto tsx para usar hooks",
            "refatore UserProfile.tsx para usar hooks",
        ),
        (
            "rode ponto barra scripts barra build ponto sh",
            "rode ./scripts/build.sh",
        ),
        (
            "abra ponto ponto barra config ponto toml",
            "abra ../config.toml",
        ),
        ("abra ponto gitignore", "abra .gitignore"),
        ("abra barra etc barra hosts", "abra /etc/hosts"),
        (
            "Abra src, barra, api, barra, client, ponto, ts.",
            "Abra src/api/client.ts.",
        ),
        (
            "abra ações barra relatório ponto md",
            "abra ações/relatório.md",
        ),
        ("abra 日本語 ponto txt", "abra 日本語.txt"),
    ]);
}

#[test]
fn converts_urls_emails_scopes_and_commit_prefixes() {
    check(&[
        (
            "abra https dois pontos barra barra exemplo ponto com barra docs",
            "abra https://exemplo.com/docs",
        ),
        (
            "suba em localhost dois pontos 3000",
            "suba em localhost:3000",
        ),
        ("instale arroba types barra node", "instale @types/node"),
        (
            "escreva para dev arroba exemplo ponto com",
            "escreva para dev@exemplo.com",
        ),
        (
            "faça o commit com a mensagem fix dois pontos handle empty response",
            "faça o commit com a mensagem fix: handle empty response",
        ),
        (
            "use feat dois pontos adiciona ditado",
            "use feat: adiciona ditado",
        ),
    ]);
}

#[test]
fn converts_numbers_between_digits() {
    check(&[
        (
            "suba a versão para 2 ponto 1 ponto 0",
            "suba a versão para 2.1.0",
        ),
        ("use 3 ponto 14 como pi", "use 3.14 como pi"),
        (
            "a linha 42 usa as portas 8080 e 3000",
            "a linha 42 usa as portas 8080 e 3000",
        ),
    ]);
}

#[test]
fn builds_identifiers_when_case_is_named() {
    check(&[
        (
            "renomeie camel case get user by id para camel case fetch user by id",
            "renomeie getUserById para fetchUserById",
        ),
        (
            "a constante snake case max retries vale 3",
            "a constante max_retries vale 3",
        ),
        (
            "crie o tipo pascal case user profile",
            "crie o tipo UserProfile",
        ),
        (
            "crie a branch kebab case voice input",
            "crie a branch voice-input",
        ),
        ("Camel case, get user.", "getUser."),
        (
            "já existe getUserById e fetch_user",
            "já existe getUserById e fetch_user",
        ),
        ("explique o que é camel case", "explique o que é camel case"),
    ]);
}

#[test]
fn leaves_ordinary_prose_alone() {
    for text in [
        "",
        "   ",
        "esse ponto de vista é válido",
        "ponto final",
        "ponto a ponto",
        "chegou na barra de rolagem",
        "a barra de ferramentas e o ponto de entrada",
        "um traço de humor",
        "marcou dois pontos no jogo",
        "pegue uma arroba de carne",
        "o underline do texto",
        "o ponto c da questão",
        "git status --short",
        "src/api/client.ts e getUserById",
        "olá, tudo bem? 🙂 café",
    ] {
        assert_eq!(conv(text), text, "changed: {text:?}");
    }
}

#[test]
fn preserves_whitespace_and_line_structure() {
    check(&[
        (
            "abra src barra main ponto rs\ne rode git status traço traço short",
            "abra src/main.rs\ne rode git status --short",
        ),
        ("  a\tb  ", "  a\tb  "),
        // A line break is not a join: the words are not one token.
        ("abra src\nbarra api", "abra src\nbarra api"),
        ("abra\r\nsrc barra main ponto rs", "abra\r\nsrc/main.rs"),
    ]);
}

#[test]
fn never_introduces_control_characters() {
    // Existing controls are the caller's problem (voice_draft rejects them);
    // the converter must neither add nor use them to build tokens.
    assert_eq!(
        conv("src\u{1b} barra api barra x"),
        "src\u{1b} barra api barra x"
    );
    for input in [
        "abra src barra api barra client ponto ts",
        "rode git log traço traço oneline traço n 10",
        "camel case get user by id",
        "arroba types barra node",
        "https dois pontos barra barra a ponto com",
        "naïve 日本語 🙂 ponto md",
    ] {
        let out = conv(input);
        assert!(
            !out.chars().any(|c| c.is_control()),
            "control char in {out:?}"
        );
    }
}
