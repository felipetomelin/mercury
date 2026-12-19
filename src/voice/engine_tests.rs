use super::*;

/// Unique scratch directory removed on drop. Nothing here touches the real
/// microphone or a real whisper binary.
struct Dir(PathBuf);

impl Dir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "mercury-voice-test-{label}-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn files(&self) -> Vec<String> {
        let mut names = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        names.sort();
        names
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn pcm(samples: usize, rate: f64) -> Pcm {
    Pcm {
        samples: (0..samples)
            .map(|i| (i as f32 / 100.0).sin() * 0.5)
            .collect(),
        sample_rate: rate,
    }
}

#[test]
fn wav_has_a_valid_16khz_mono_16bit_header() {
    let wav = encode_wav16(&[0.0, 1.0, -1.0, 2.0, f32::NAN]);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 36 + 10);
    assert_eq!(&wav[8..16], b"WAVEfmt ");
    assert_eq!(u16::from_le_bytes(wav[20..22].try_into().unwrap()), 1);
    assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
    assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
    assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
    assert_eq!(&wav[36..40], b"data");
    assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 10);
    let values: Vec<i16> = wav[44..]
        .chunks(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    // Out of range values clamp; NaN is silence, never a panic or a spike.
    assert_eq!(values, vec![0, i16::MAX, -i16::MAX, i16::MAX, 0]);
}

#[test]
fn resampling_targets_16khz_and_tolerates_bad_input() {
    assert_eq!(resample_to_16k(&vec![0.1; 48_000], 48_000.0).len(), 16_000);
    assert_eq!(resample_to_16k(&vec![0.1; 8_000], 8_000.0).len(), 16_000);
    assert_eq!(resample_to_16k(&vec![0.1; 44_100], 44_100.0).len(), 16_000);
    assert_eq!(
        resample_to_16k(&[0.2, f32::INFINITY], 16_000.0),
        vec![0.2, 0.0]
    );
    assert!(resample_to_16k(&[], 16_000.0).is_empty());
    assert!(resample_to_16k(&[0.1], 0.0).is_empty());
    assert!(resample_to_16k(&[0.1], f64::NAN).is_empty());
    assert!(resample_to_16k(&[0.1], 8_000.0).len() <= 2);
}

#[cfg(unix)]
#[test]
fn temp_wav_is_private_and_removed_on_drop_and_on_panic() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Dir::new("wav");
    let file = TempWav::create(&dir.0, b"RIFFdata").unwrap();
    let path = file.path().to_path_buf();
    assert_eq!(std::fs::read(&path).unwrap(), b"RIFFdata");
    assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    drop(file);
    assert!(dir.files().is_empty());

    let panicked = std::panic::catch_unwind(|| {
        let _guard = TempWav::create(&dir.0, b"x").unwrap();
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
        panic!("engine blew up");
    });
    assert!(panicked.is_err());
    assert!(dir.files().is_empty(), "{:?}", dir.files());
}

#[test]
fn temp_wav_never_reuses_or_follows_an_existing_path() {
    let dir = Dir::new("excl");
    let first = TempWav::create(&dir.0, b"a").unwrap();
    let second = TempWav::create(&dir.0, b"b").unwrap();
    assert_ne!(first.path(), second.path());
    // A missing directory fails cleanly and leaves nothing behind.
    assert!(TempWav::create(&dir.0.join("missing"), b"c").is_err());
}

fn config(model: Option<&Path>, cli: Option<&Path>) -> VoiceConfig {
    VoiceConfig {
        enabled: true,
        model_path: model.map(Path::to_path_buf),
        whisper_cli_path: cli.map(Path::to_path_buf),
        language: "pt".into(),
        prompt: None,
    }
}

#[test]
fn missing_model_or_binary_is_reported_without_side_effects() {
    let dir = Dir::new("cfg");
    let none = std::ffi::OsString::new();
    let err =
        WhisperCli::from_config_in(&config(None, None), Some(&none), dir.0.clone()).unwrap_err();
    assert!(err.contains("Modelo de voz não configurado"), "{err}");

    let absent = dir.0.join("ggml.bin");
    let err = WhisperCli::from_config_in(&config(Some(&absent), None), Some(&none), dir.0.clone())
        .unwrap_err();
    assert!(err.contains("Modelo de voz não encontrado"), "{err}");

    std::fs::write(&absent, b"model").unwrap();
    let err = WhisperCli::from_config_in(&config(Some(&absent), None), Some(&none), dir.0.clone())
        .unwrap_err();
    assert!(err.contains("whisper-cli não encontrado"), "{err}");
    let err =
        WhisperCli::from_config_in(&config(Some(&absent), None), None, dir.0.clone()).unwrap_err();
    assert!(err.contains("whisper-cli não encontrado"), "{err}");

    let missing_cli = dir.0.join("nope");
    let err = WhisperCli::from_config_in(
        &config(Some(&absent), Some(&missing_cli)),
        Some(&none),
        dir.0.clone(),
    )
    .unwrap_err();
    assert!(err.contains("whisper-cli não encontrado"), "{err}");
}

#[cfg(unix)]
mod process {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    struct Fixture {
        dir: Dir,
        scratch: PathBuf,
        engine: WhisperCli,
    }

    /// `body` is a POSIX shell script standing in for whisper-cli. It can
    /// write next to itself through `$OUT`.
    fn fixture(body: &str, prompt: Option<&str>) -> Fixture {
        let dir = Dir::new("proc");
        let bin = dir.0.join("bin");
        let scratch = dir.0.join("scratch");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&scratch).unwrap();
        let cli = bin.join("whisper-cli");
        let script = format!("#!/bin/sh\nOUT='{}'\n{body}\n", dir.0.display());
        std::fs::write(&cli, script).unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
        let model = dir.0.join("ggml-test.bin");
        std::fs::write(&model, b"not a real model").unwrap();
        let mut voice = config(Some(&model), Some(&cli));
        voice.prompt = prompt.map(str::to_owned);
        let engine = WhisperCli::from_config_in(&voice, None, scratch.clone()).unwrap();
        Fixture {
            dir,
            scratch,
            engine,
        }
    }

    fn read(fixture: &Fixture, name: &str) -> String {
        std::fs::read_to_string(fixture.dir.0.join(name)).unwrap()
    }

    #[test]
    fn success_passes_an_argument_vector_and_removes_the_wav() {
        let hostile = "$(touch pwned); \"quoted\" `id`";
        let f = fixture(
            r#"
for a in "$@"; do printf '%s\n' "$a"; done > "$OUT/args.txt"
while [ $# -gt 0 ]; do [ "$1" = "-f" ] && wav="$2"; shift; done
ls -l "$wav" > "$OUT/ls.txt"
head -c 4 "$wav" > "$OUT/magic.txt"
printf '  Olá mundo \n\n[BLANK_AUDIO]\n segunda linha\n'
"#,
            Some(hostile),
        );
        let text = f
            .engine
            .transcribe(&pcm(48_000, 48_000.0), &CancelToken::default())
            .unwrap();
        assert_eq!(text, "Olá mundo segunda linha");

        let args = read(&f, "args.txt");
        let args: Vec<&str> = args.lines().collect();
        assert_eq!(args[0], "-m");
        assert!(args[1].ends_with("ggml-test.bin"));
        assert_eq!(args[2], "-f");
        assert!(
            args[3].starts_with(f.scratch.to_str().unwrap()) && args[3].ends_with(".wav"),
            "{args:?}"
        );
        assert_eq!(&args[4..], ["-l", "pt", "-nt", "-np", "--prompt", hostile]);
        assert!(
            read(&f, "ls.txt").starts_with("-rw-------"),
            "{}",
            read(&f, "ls.txt")
        );
        assert_eq!(read(&f, "magic.txt"), "RIFF");
        assert!(!f.dir.0.join("pwned").exists());
        assert!(f.dir.files().iter().all(|name| name != "pwned"));
        assert!(
            std::fs::read_dir(&f.scratch).unwrap().next().is_none(),
            "temporary WAV left behind"
        );
    }

    #[test]
    fn prompt_is_omitted_when_not_configured() {
        let f = fixture(r#"printf '%s\n' "$@" > "$OUT/args.txt"; echo ok"#, None);
        f.engine
            .transcribe(&pcm(1_600, 16_000.0), &CancelToken::default())
            .unwrap();
        assert!(!read(&f, "args.txt").contains("--prompt"));
    }

    #[test]
    fn failure_reports_stderr_and_removes_the_wav() {
        let f = fixture("echo 'modelo corrompido' >&2; exit 3", None);
        let err = f
            .engine
            .transcribe(&pcm(1_600, 16_000.0), &CancelToken::default())
            .unwrap_err();
        let TranscribeError::Failed(message) = err else {
            panic!("expected failure")
        };
        assert!(message.contains("modelo corrompido"), "{message}");
        assert!(std::fs::read_dir(&f.scratch).unwrap().next().is_none());
    }

    #[test]
    fn cancelling_a_running_engine_kills_it_and_removes_the_wav() {
        let f = fixture("exec sleep 30", None);
        let cancel = CancelToken::default();
        let remote = cancel.clone();
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            remote.cancel();
        });
        let started = Instant::now();
        let outcome = f.engine.transcribe(&pcm(1_600, 16_000.0), &cancel);
        canceller.join().unwrap();
        assert_eq!(outcome, Err(TranscribeError::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(10));
        assert!(std::fs::read_dir(&f.scratch).unwrap().next().is_none());
    }

    #[test]
    fn already_cancelled_never_creates_a_file_or_a_process() {
        let f = fixture("touch \"$OUT/ran\"", None);
        let cancel = CancelToken::default();
        cancel.cancel();
        assert_eq!(
            f.engine.transcribe(&pcm(1_600, 16_000.0), &cancel),
            Err(TranscribeError::Cancelled)
        );
        assert!(!f.dir.0.join("ran").exists());
        assert!(std::fs::read_dir(&f.scratch).unwrap().next().is_none());
    }

    #[test]
    fn timeout_kills_the_engine_and_removes_the_wav() {
        let mut f = fixture("exec sleep 30", None);
        f.engine.timeout = Duration::from_millis(200);
        let outcome = f
            .engine
            .transcribe(&pcm(1_600, 16_000.0), &CancelToken::default());
        assert!(matches!(outcome, Err(TranscribeError::Failed(m)) if m.contains("tempo esgotado")));
        assert!(std::fs::read_dir(&f.scratch).unwrap().next().is_none());
    }

    #[test]
    fn descendant_holding_the_pipes_does_not_block_or_survive() {
        let mut f = fixture("(sleep 4; touch \"$OUT/orphan\") & exit 0", None);
        f.engine.timeout = Duration::from_secs(30);
        let started = Instant::now();
        let outcome = f
            .engine
            .transcribe(&pcm(1_600, 16_000.0), &CancelToken::default());
        assert!(outcome.is_ok(), "{outcome:?}");
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(std::fs::read_dir(&f.scratch).unwrap().next().is_none());
        std::thread::sleep(Duration::from_secs(5));
        assert!(!f.dir.0.join("orphan").exists(), "descendant survived");
    }

    #[test]
    fn cancel_kills_descendants_of_the_engine() {
        let f = fixture("(sleep 3; touch \"$OUT/orphan\") & sleep 30", None);
        let cancel = CancelToken::default();
        let remote = cancel.clone();
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            remote.cancel();
        });
        let outcome = f.engine.transcribe(&pcm(1_600, 16_000.0), &cancel);
        canceller.join().unwrap();
        assert_eq!(outcome, Err(TranscribeError::Cancelled));
        std::thread::sleep(Duration::from_secs(4));
        assert!(!f.dir.0.join("orphan").exists(), "descendant survived");
    }

    #[test]
    fn unwritable_scratch_fails_without_running_the_engine() {
        let mut f = fixture("touch \"$OUT/ran\"", None);
        f.engine.scratch_dir = f.dir.0.join("does-not-exist");
        let outcome = f
            .engine
            .transcribe(&pcm(1_600, 16_000.0), &CancelToken::default());
        assert!(matches!(outcome, Err(TranscribeError::Failed(_))));
        assert!(!f.dir.0.join("ran").exists());
    }

    #[test]
    fn binary_is_found_in_path_when_not_configured() {
        let f = fixture("echo ok", None);
        let path = std::env::join_paths([f.dir.0.join("bin")]).unwrap();
        let model = f.dir.0.join("ggml-test.bin");
        let engine =
            WhisperCli::from_config_in(&config(Some(&model), None), Some(&path), f.scratch.clone())
                .unwrap();
        assert_eq!(engine.cli, f.dir.0.join("bin").join("whisper-cli"));
    }
}
