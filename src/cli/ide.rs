use std::sync::Arc;

use crate::ide::{IdeConfig, IdeServer, SocketBackend};

struct IdeArgs {
    port: u16,
    open: bool,
}

fn parse_args(args: &[String]) -> Result<IdeArgs, String> {
    let mut parsed = IdeArgs {
        port: 0,
        open: false,
    };
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--open" => parsed.open = true,
            "--port" => {
                let value = iter.next().ok_or("missing value for --port")?;
                parsed.port = value
                    .parse()
                    .map_err(|_| format!("invalid port: {value}"))?;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(parsed)
}

pub(super) fn run_ide_command(args: &[String]) -> std::io::Result<i32> {
    if matches!(
        args.first().map(String::as_str),
        Some("help" | "--help" | "-h")
    ) {
        print_ide_help();
        return Ok(0);
    }
    let args = match parse_args(args) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            print_ide_help();
            return Ok(2);
        }
    };
    let server = IdeServer::start(
        IdeConfig::loopback(args.port),
        Arc::new(SocketBackend::local()),
    )?;
    // A URL com o token é a única saída que o contém; nunca vai para log.
    println!("{}", server.url());
    eprintln!(
        "Mercury IDE listening on {} (Ctrl-C to stop)",
        server.addr()
    );
    if args.open {
        open_browser(&server.url());
    }
    loop {
        std::thread::park();
    }
}

fn open_browser(url: &str) {
    // The bootstrap credential must not be visible in process arguments.
    #[cfg(any(target_os = "macos", windows))]
    {
        use std::io::Write;
        #[cfg(target_os = "macos")]
        let (program, args, script) =
            ("osascript", vec!["-"], format!("open location \"{url}\"\n"));
        #[cfg(windows)]
        let (program, args, script) = (
            "powershell.exe",
            vec!["-NoProfile", "-NonInteractive", "-Command", "-"],
            format!("Start-Process '{url}'\n"),
        );
        let result = std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .and_then(|mut child| child.stdin.take().unwrap().write_all(script.as_bytes()));
        if result.is_err() {
            eprintln!("could not open a browser; open the URL above manually");
        }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        // xdg-open accepts URLs only in argv. Open the public shell, not the secret.
        let public_url = url.split('#').next().unwrap_or(url);
        let _ = std::process::Command::new("xdg-open")
            .arg(public_url)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        eprintln!("open the full URL above to authenticate this browser tab");
    }
}

fn print_ide_help() {
    eprintln!("usage: mercury ide [--port <port>] [--open]");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn defaults_to_ephemeral_port_without_opening_a_browser() {
        let args = parse_args(&[]).unwrap();
        assert_eq!((args.port, args.open), (0, false));
    }

    #[test]
    fn parses_port_and_open() {
        let args = parse_args(&strings(&["--port", "4010", "--open"])).unwrap();
        assert_eq!((args.port, args.open), (4010, true));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn browser_launcher_does_not_put_secret_in_arguments() {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(dir) = std::env::var("MERCURY_TEST_BROWSER_LAUNCH") {
            // Only this child test process changes PATH; no real browser is launched.
            unsafe {
                std::env::set_var("PATH", &dir);
            }
            open_browser("http://127.0.0.1:4010/#t=SYNTHETIC");
            return;
        }
        let dir = std::env::temp_dir().join(format!("mercury-browser-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let capture = dir.join("capture");
        for program in ["open", "osascript"] {
            let path = dir.join(program);
            std::fs::write(
                &path,
                format!(
                    "#!/bin/sh\n{{ printf '%s ' \"$@\"; printf '\\n'; /bin/cat; }} > '{}.tmp'\n/bin/mv '{}.tmp' '{}'\n",
                    capture.display(),
                    capture.display(),
                    capture.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "cli::ide::tests::browser_launcher_does_not_put_secret_in_arguments",
            ])
            .env("MERCURY_TEST_BROWSER_LAUNCH", &dir)
            .status()
            .unwrap();
        assert!(status.success());
        for _ in 0..100 {
            if capture.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let text = std::fs::read_to_string(capture).unwrap();
        assert!(
            !text.lines().next().unwrap().contains("SYNTHETIC"),
            "secret in argv"
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(
            text.contains("SYNTHETIC"),
            "bootstrap must reach browser via stdin"
        );
    }

    #[test]
    fn rejects_unknown_and_malformed_args() {
        assert!(parse_args(&strings(&["--bind", "0.0.0.0"])).is_err());
        assert!(parse_args(&strings(&["--port"])).is_err());
        assert!(parse_args(&strings(&["--port", "x"])).is_err());
    }
}
