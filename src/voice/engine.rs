//! Local transcription port for dictation.
//!
//! `Transcriber` takes mono `f32` PCM plus its sample rate and returns text.
//! `WhisperCli` is the real adapter: it runs the user's `whisper-cli`
//! (whisper.cpp) with the user's model, because that binary only reads files.
//! The audio therefore goes to a private temporary WAV (mode 0600) that is
//! removed on every path: success, failure, timeout, cancellation and panic.
//!
//! No model is bundled or downloaded, no network is used and no shell string
//! is built: the binary is started with an argument vector.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::config::VoiceConfig;

const WHISPER_SAMPLE_RATE: u32 = 16_000;
const WHISPER_CLI_NAME: &str = "whisper-cli";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
const POLL_INTERVAL: Duration = Duration::from_millis(20);
const PIPE_CAP: usize = 64 * 1024;
const DETAIL_CAP: usize = 400;

/// Mono PCM as captured, at the device's native rate.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pcm {
    pub(crate) samples: Vec<f32>,
    pub(crate) sample_rate: f64,
}

/// Cooperative cancellation shared with a running transcription.
#[derive(Clone, Debug, Default)]
pub(crate) struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub(crate) fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TranscribeError {
    Cancelled,
    Failed(String),
}

pub(crate) trait Transcriber: Send + Sync {
    fn transcribe(&self, pcm: &Pcm, cancel: &CancelToken) -> Result<String, TranscribeError>;
}

#[derive(Debug)]
pub(crate) struct WhisperCli {
    cli: PathBuf,
    model: PathBuf,
    language: String,
    prompt: Option<String>,
    scratch_dir: PathBuf,
    timeout: Duration,
}

impl WhisperCli {
    /// Fails with a user-facing message when the model or binary is missing.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn from_config(config: &VoiceConfig) -> Result<Self, String> {
        Self::from_config_in(
            config,
            std::env::var_os("PATH").as_deref(),
            std::env::temp_dir(),
        )
    }

    fn from_config_in(
        config: &VoiceConfig,
        path_var: Option<&std::ffi::OsStr>,
        scratch_dir: PathBuf,
    ) -> Result<Self, String> {
        let model = config.resolved_model_path().ok_or_else(|| {
            "Modelo de voz não configurado: defina model_path em [voice]".to_owned()
        })?;
        if !model.is_file() {
            return Err(format!("Modelo de voz não encontrado: {}", model.display()));
        }
        let cli = match config.resolved_whisper_cli_path() {
            Some(path) if is_executable_file(&path) => path,
            Some(path) => {
                return Err(format!("whisper-cli não encontrado: {}", path.display()));
            }
            None => find_in_path(path_var, WHISPER_CLI_NAME).ok_or_else(|| {
                "whisper-cli não encontrado: instale o whisper.cpp ou defina whisper_cli_path em [voice]"
                    .to_owned()
            })?,
        };
        Ok(Self {
            cli,
            model,
            language: config.language.clone(),
            prompt: config.prompt.clone(),
            scratch_dir,
            timeout: DEFAULT_TIMEOUT,
        })
    }

    fn command(&self, wav: &Path) -> Command {
        let mut command = Command::new(&self.cli);
        command
            .arg("-m")
            .arg(&self.model)
            .arg("-f")
            .arg(wav)
            .arg("-l")
            .arg(&self.language)
            .arg("-nt")
            .arg("-np");
        if let Some(prompt) = &self.prompt {
            command.arg("--prompt").arg(prompt);
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Own process group so descendants can be killed with the engine.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        command
    }
}

impl Transcriber for WhisperCli {
    fn transcribe(&self, pcm: &Pcm, cancel: &CancelToken) -> Result<String, TranscribeError> {
        if cancel.is_cancelled() {
            return Err(TranscribeError::Cancelled);
        }
        let wav = encode_wav16(&resample_to_16k(&pcm.samples, pcm.sample_rate));
        // Dropped on every exit below, including unwinding.
        let file = TempWav::create(&self.scratch_dir, &wav)
            .map_err(|err| TranscribeError::Failed(format!("sem arquivo temporário: {err}")))?;
        let mut child = self.command(file.path()).spawn().map_err(|err| {
            TranscribeError::Failed(format!("falha ao iniciar whisper-cli: {err}"))
        })?;
        let stdout = drain(child.stdout.take());
        let stderr = drain(child.stderr.take());
        let started = Instant::now();
        let status = loop {
            if cancel.is_cancelled() {
                stop_child(&mut child);
                return Err(TranscribeError::Cancelled);
            }
            if started.elapsed() > self.timeout {
                stop_child(&mut child);
                return Err(TranscribeError::Failed(
                    "tempo esgotado na transcrição".into(),
                ));
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => std::thread::sleep(POLL_INTERVAL),
                Err(err) => {
                    stop_child(&mut child);
                    return Err(TranscribeError::Failed(format!("whisper-cli: {err}")));
                }
            }
        };
        // The engine exited: drop any descendant still holding the pipes, then
        // drain them within the same deadline and while honouring cancellation.
        kill_group(&child);
        while !(stdout.is_finished() && stderr.is_finished()) {
            if cancel.is_cancelled() {
                return Err(TranscribeError::Cancelled);
            }
            if started.elapsed() > self.timeout {
                return Err(TranscribeError::Failed(
                    "tempo esgotado na transcrição".into(),
                ));
            }
            std::thread::sleep(POLL_INTERVAL);
        }
        let stdout = stdout.join().unwrap_or_default();
        let stderr = stderr.join().unwrap_or_default();
        if !status.success() {
            let detail = String::from_utf8_lossy(&stderr);
            let detail: String = detail.trim().chars().take(DETAIL_CAP).collect();
            return Err(TranscribeError::Failed(if detail.is_empty() {
                format!("whisper-cli terminou com {status}")
            } else {
                format!("whisper-cli terminou com {status}: {detail}")
            }));
        }
        Ok(clean_output(&String::from_utf8_lossy(&stdout)))
    }
}

/// SIGKILLs the engine's whole process group (Unix; it leads its own group).
fn kill_group(child: &Child) {
    #[cfg(unix)]
    // SAFETY: plain syscall on the group the child leads.
    unsafe {
        libc::killpg(child.id() as i32, libc::SIGKILL);
    }
    #[cfg(not(unix))]
    let _ = child;
}

fn stop_child(child: &mut Child) {
    kill_group(child);
    let _ = child.kill();
    let _ = child.wait();
}

/// Read a pipe to the end on its own thread so the child never blocks on a
/// full pipe; only the first `PIPE_CAP` bytes are kept.
fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let Some(mut pipe) = pipe else { return kept };
        let mut chunk = [0u8; 4096];
        while let Ok(read) = pipe.read(&mut chunk) {
            if read == 0 {
                break;
            }
            if kept.len() < PIPE_CAP {
                kept.extend_from_slice(&chunk[..read]);
            }
        }
        kept
    })
}

/// whisper-cli prints one segment per line. Join them into one line of text.
fn clean_output(raw: &str) -> String {
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && *line != "[BLANK_AUDIO]")
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_executable_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

fn find_in_path(path_var: Option<&std::ffi::OsStr>, name: &str) -> Option<PathBuf> {
    std::env::split_paths(path_var?)
        .map(|dir| dir.join(name))
        .find(|candidate| is_executable_file(candidate))
}

/// Temporary WAV, created exclusively with mode 0600 and removed on drop.
pub(crate) struct TempWav {
    path: PathBuf,
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

impl TempWav {
    pub(crate) fn create(dir: &Path, bytes: &[u8]) -> std::io::Result<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let name = format!(
            "mercury-voice-{}-{nanos}-{}.wav",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = dir.join(name);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path)?;
        // From here on `Drop` owns cleanup, even if the write fails.
        let guard = Self { path };
        file.write_all(bytes)?;
        file.flush()?;
        Ok(guard)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempWav {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Convert to 16 kHz mono. Averages when downsampling and interpolates when
/// upsampling. Non-finite samples become silence.
pub(crate) fn resample_to_16k(samples: &[f32], sample_rate: f64) -> Vec<f32> {
    let clean = |value: f32| {
        if value.is_finite() {
            value.clamp(-1.0, 1.0)
        } else {
            0.0
        }
    };
    if samples.is_empty() || !(sample_rate.is_finite() && sample_rate > 0.0) {
        return Vec::new();
    }
    if (sample_rate - f64::from(WHISPER_SAMPLE_RATE)).abs() < f64::EPSILON {
        return samples.iter().copied().map(clean).collect();
    }
    let ratio = sample_rate / f64::from(WHISPER_SAMPLE_RATE);
    let out_len = (samples.len() as f64 / ratio).floor() as usize;
    (0..out_len)
        .map(|index| {
            let start = index as f64 * ratio;
            if ratio > 1.0 {
                let from = start.floor() as usize;
                let to = ((start + ratio).ceil() as usize)
                    .min(samples.len())
                    .max(from + 1);
                let window = &samples[from..to];
                window.iter().copied().map(clean).sum::<f32>() / window.len() as f32
            } else {
                let from = start.floor() as usize;
                let next = (from + 1).min(samples.len() - 1);
                let frac = (start - from as f64) as f32;
                clean(samples[from]) * (1.0 - frac) + clean(samples[next]) * frac
            }
        })
        .collect()
}

/// 16 kHz mono 16-bit PCM WAV.
pub(crate) fn encode_wav16(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + samples.len() * 2);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&WHISPER_SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(WHISPER_SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
        wav.extend_from_slice(&value.to_le_bytes());
    }
    wav
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
