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
    #[cfg(target_os = "macos")]
    let command = ("open", vec![url]);
    #[cfg(windows)]
    let command = ("rundll32", vec!["url.dll,FileProtocolHandler", url]);
    #[cfg(not(any(target_os = "macos", windows)))]
    let command = ("xdg-open", vec![url]);
    if std::process::Command::new(command.0)
        .args(command.1)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_err()
    {
        eprintln!("could not open a browser; open the URL above manually");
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

    #[test]
    fn rejects_unknown_and_malformed_args() {
        assert!(parse_args(&strings(&["--bind", "0.0.0.0"])).is_err());
        assert!(parse_args(&strings(&["--port"])).is_err());
        assert!(parse_args(&strings(&["--port", "x"])).is_err());
    }
}
