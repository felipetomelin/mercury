use std::io;
use std::process::Output;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Teto da saída capturada de um comando SSH. A resposta legítima de
/// preparação/descoberta é pequena; acima disso o host remoto está errado ou
/// hostil, então stdout estourado aborta o comando.
pub(super) const MAX_CAPTURED_STDOUT: usize = 4 * 1024 * 1024;
/// stderr é só diagnóstico: guarda o início e descarta o excedente (sem
/// bloquear o processo), em vez de falhar o comando.
pub(super) const MAX_CAPTURED_STDERR: usize = 1024 * 1024;

/// Lê até `cap` bytes e continua esvaziando o pipe, descartando o resto.
/// Devolve os bytes guardados e se houve excedente. `on_overflow` roda uma vez,
/// no primeiro byte descartado.
pub(super) fn read_capped(
    mut reader: impl io::Read,
    cap: usize,
    on_overflow: impl Fn(),
) -> io::Result<(Vec<u8>, bool)> {
    let mut kept = Vec::new();
    let mut buffer = [0_u8; 8 * 1024];
    let mut overflowed = false;
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let room = cap.saturating_sub(kept.len());
        kept.extend_from_slice(&buffer[..read.min(room)]);
        if read > room && !overflowed {
            overflowed = true;
            on_overflow();
        }
    }
    Ok((kept, overflowed))
}

pub(super) fn wait_with_output_timeout(
    mut child: std::process::Child,
    timeout: Duration,
) -> io::Result<Output> {
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("SSH command stdout was not captured"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("SSH command stderr was not captured"))?;
    let stdout_overflow = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stdout_overflow);
    let stdout = thread::spawn(move || {
        read_capped(stdout, MAX_CAPTURED_STDOUT, || {
            flag.store(true, Ordering::SeqCst)
        })
    });
    let stderr = thread::spawn(move || read_capped(stderr, MAX_CAPTURED_STDERR, || {}));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout.join();
                let _ = stderr.join();
                return Err(error);
            }
        }
        if stdout_overflow.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout.join();
            let _ = stderr.join();
            return Err(io::Error::other(
                "noninteractive SSH command output exceeded the capture limit",
            ));
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout.join();
            let _ = stderr.join();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "noninteractive SSH command timed out",
            ));
        }
        thread::sleep(POLL_INTERVAL);
    };
    let stdout = stdout
        .join()
        .map_err(|_| io::Error::other("SSH stdout reader panicked"))??
        .0;
    let stderr = stderr
        .join()
        .map_err(|_| io::Error::other("SSH stderr reader panicked"))??
        .0;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn timeout_kills_the_child() {
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg("exec sleep 10")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let started = Instant::now();
        let error = wait_with_output_timeout(command.spawn().unwrap(), Duration::from_millis(25))
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn runaway_stdout_is_killed_instead_of_accumulated() {
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg("exec yes")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let started = Instant::now();
        let error = wait_with_output_timeout(command.spawn().unwrap(), Duration::from_secs(20))
            .unwrap_err();
        assert!(error.to_string().contains("capture limit"), "{error}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn runaway_stderr_is_truncated_without_failing_the_command() {
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg("head -c 3000000 /dev/zero >&2; echo ok")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let output =
            wait_with_output_timeout(command.spawn().unwrap(), Duration::from_secs(20)).unwrap();
        assert_eq!(output.stdout, b"ok\n");
        assert_eq!(output.stderr.len(), MAX_CAPTURED_STDERR);
    }
}
