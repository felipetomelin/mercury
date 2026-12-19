use mercury_knowledge::backend::contains_recognizable_secret as secret;

#[test]
fn recognizes_common_secret_formats() {
    let samples = [
        concat!("key ", "sk-ant-", "api03-FAKEFAKEFAKE"),
        concat!("key ", "sk-proj-", "FAKEFAKEFAKEFAKEFAKEFAKE"),
        concat!("tok ", "ghp_", "FAKEFAKEFAKEFAKEFAKEFAKEFAKEFAKEFAKE"),
        concat!("tok ", "github_pat_", "FAKEFAKEFAKE"),
        concat!("tok ", "glpat-", "FAKEFAKEFAKEFAKEFAKE"),
        concat!("tok ", "xoxb-", "1234567890-FAKE"),
        concat!("aws ", "AKIA", "FAKEFAKEFAKEFAKE"),
        concat!("aws ", "ASIA", "FAKEFAKEFAKEFAKE"),
        "Authorization: Bearer abc.def",
        "curl -H 'authorization: basic dXNlcjpwYXNz'",
        "bearer FAKEFAKEFAKEFAKEFAKE",
        concat!(
            "jwt ",
            "eyJhbGciOiJIUzI1NiJ9",
            ".eyJzdWIiOiJmYWtlIn0",
            ".c2lnbmF0dXJl"
        ),
        "-----BEGIN PRIVATE KEY-----",
        "-----BEGIN RSA PRIVATE KEY-----",
        "-----BEGIN EC PRIVATE KEY-----",
        "-----BEGIN OPENSSH PRIVATE KEY-----",
        "-----BEGIN ENCRYPTED PRIVATE KEY-----",
        "postgres://user:hunter2pass@db.example/app",
        "https://deploy:s3cr3t@example.com/repo.git",
        "password = \"correct-horse\"",
        "{\"api_key\": \"abcdef123456\"}",
        "SECRET=abcdefgh1234",
    ];
    for sample in samples {
        assert!(secret(sample), "not detected: {sample}");
    }
}

#[test]
fn ignores_ordinary_text() {
    let samples = [
        "The task-runner skips the sk- prefix docs",
        "see https://example.com/path and user@example.com",
        "set the password field in the form",
        "token: short",
        "Bearer of bad news",
        "ask AKIA about it",
        "nothing to see here",
    ];
    for sample in samples {
        assert!(!secret(sample), "false positive: {sample}");
    }
}
