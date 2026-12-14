//! Production `DictationBackend`: an `AudioCapture` plus a `Transcriber`.
//!
//! The transcriber is built from `[voice]` at each start, so a config reload
//! takes effect without a restart and a missing model fails before any
//! permission prompt. Transcription runs on its own thread; the TUI polls for
//! results and ignores any that no longer match the live session.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;

use crate::config::VoiceConfig;
use crate::voice_dictation::{DictationBackend, DictationUnavailable};
use crate::voice_engine::{CancelToken, Pcm, TranscribeError, Transcriber};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CapturePermission {
    Authorized,
    NotDetermined,
    Denied,
}

pub(crate) trait CaptureSession {
    /// Ends capture and returns the PCM, or `None` when nothing was captured.
    fn stop(self: Box<Self>) -> Result<Option<Pcm>, String>;
    /// Discards the audio without returning it.
    fn cancel(self: Box<Self>);
}

pub(crate) trait AudioCapture {
    /// Never prompts and never opens the input.
    fn permission(&self) -> Result<CapturePermission, String>;
    /// Only after an explicit user action.
    fn request_permission(&mut self) -> Result<(), String>;
    /// Requires prior authorization.
    fn start(&mut self) -> Result<Box<dyn CaptureSession>, String>;
}

type TranscriberFactory = Box<dyn Fn(&VoiceConfig) -> Result<Arc<dyn Transcriber>, String>>;

enum Active {
    Recording {
        id: u64,
        session: Box<dyn CaptureSession>,
        transcriber: Arc<dyn Transcriber>,
    },
    Transcribing {
        id: u64,
        cancel: CancelToken,
        worker: JoinHandle<()>,
    },
}

impl Active {
    fn id(&self) -> u64 {
        match self {
            Self::Recording { id, .. } | Self::Transcribing { id, .. } => *id,
        }
    }
}

pub(crate) struct LocalDictation {
    capture: Box<dyn AudioCapture>,
    transcriber: TranscriberFactory,
    active: Option<Active>,
    results_tx: Sender<(u64, Result<String, String>)>,
    results_rx: Receiver<(u64, Result<String, String>)>,
}

impl LocalDictation {
    pub(crate) fn new(
        capture: Box<dyn AudioCapture>,
        transcriber: impl Fn(&VoiceConfig) -> Result<Arc<dyn Transcriber>, String> + 'static,
    ) -> Self {
        let (results_tx, results_rx) = channel();
        Self {
            capture,
            transcriber: Box::new(transcriber),
            active: None,
            results_tx,
            results_rx,
        }
    }

    /// Production wiring: macOS microphone plus `whisper-cli`.
    #[cfg(target_os = "macos")]
    #[cfg_attr(test, allow(dead_code))] // The suite injects fakes and never opens a microphone.
    pub(crate) fn system() -> Self {
        Self::new(Box::new(MacCapture), |config| {
            crate::voice_engine::WhisperCli::from_config(config)
                .map(|engine| Arc::new(engine) as Arc<dyn Transcriber>)
        })
    }
}

impl DictationBackend for LocalDictation {
    fn start(&mut self, id: u64, config: &VoiceConfig) -> Result<(), DictationUnavailable> {
        if self.active.is_some() {
            return Err(DictationUnavailable(
                "Já existe um ditado em andamento".into(),
            ));
        }
        // Check the model first: no permission prompt for a feature that cannot run.
        let transcriber = (self.transcriber)(config).map_err(DictationUnavailable)?;
        match self.capture.permission().map_err(DictationUnavailable)? {
            CapturePermission::Authorized => {}
            CapturePermission::NotDetermined => {
                self.capture
                    .request_permission()
                    .map_err(DictationUnavailable)?;
                return Err(DictationUnavailable(
                    "Permissão de microfone solicitada. Autorize e acione o ditado de novo".into(),
                ));
            }
            CapturePermission::Denied => {
                return Err(DictationUnavailable(
                    "Permissão de microfone negada. Libere em Ajustes do Sistema, Privacidade e Segurança, Microfone"
                        .into(),
                ));
            }
        }
        let session = self.capture.start().map_err(DictationUnavailable)?;
        self.active = Some(Active::Recording {
            id,
            session,
            transcriber,
        });
        Ok(())
    }

    fn stop(&mut self, id: u64) -> Result<(), String> {
        if !matches!(&self.active, Some(Active::Recording { id: live, .. }) if *live == id) {
            return Err("Nenhuma gravação ativa".into());
        }
        let Some(Active::Recording {
            session,
            transcriber,
            ..
        }) = self.active.take()
        else {
            unreachable!("checked above");
        };
        let pcm = match session.stop() {
            Ok(Some(pcm)) => pcm,
            Ok(None) => return Err("Nenhum áudio capturado".into()),
            Err(err) => return Err(err),
        };
        let cancel = CancelToken::default();
        let token = cancel.clone();
        let results = self.results_tx.clone();
        let worker = std::thread::spawn(move || {
            let outcome = match transcriber.transcribe(&pcm, &token) {
                Ok(text) => Ok(text),
                Err(TranscribeError::Cancelled) => return,
                Err(TranscribeError::Failed(message)) => Err(message),
            };
            // The receiver is gone only when the TUI exited; nothing to report then.
            let _ = results.send((id, outcome));
        });
        self.active = Some(Active::Transcribing { id, cancel, worker });
        Ok(())
    }

    fn cancel(&mut self, id: u64) {
        if self.active.as_ref().map(Active::id) != Some(id) {
            return;
        }
        match self.active.take() {
            Some(Active::Recording { session, .. }) => session.cancel(),
            Some(Active::Transcribing { cancel, worker, .. }) => {
                cancel.cancel();
                // Cancellation kills the engine and removes its file within a poll interval.
                let _ = worker.join();
            }
            None => {}
        }
    }

    fn poll(&mut self) -> Vec<(u64, Result<String, String>)> {
        let mut finished = Vec::new();
        // A disconnected channel cannot happen while `results_tx` is owned here.
        while let Ok((id, outcome)) = self.results_rx.try_recv() {
            if self.active.as_ref().map(Active::id) == Some(id) {
                if let Some(Active::Transcribing { worker, .. }) = self.active.take() {
                    let _ = worker.join();
                }
                finished.push((id, outcome));
            }
        }
        finished
    }
}

impl Drop for LocalDictation {
    fn drop(&mut self) {
        // Leaving the TUI must not leave a microphone, a process or a file behind.
        if let Some(id) = self.active.as_ref().map(Active::id) {
            self.cancel(id);
        }
    }
}

#[cfg(target_os = "macos")]
struct MacCapture;

#[cfg(target_os = "macos")]
struct MacSession(crate::macos_capture::Session);

#[cfg(target_os = "macos")]
fn capture_error(error: crate::macos_capture::CaptureError) -> String {
    use crate::macos_capture::CaptureError;
    match error {
        CaptureError::PermissionRequired => "Permissão de microfone necessária".into(),
        CaptureError::PermissionUnavailable => {
            "Permissão de microfone indisponível neste sistema".into()
        }
        CaptureError::MissingUsageDescription => {
            "Este binário não declara o uso do microfone (NSMicrophoneUsageDescription); use um app assinado".into()
        }
        CaptureError::Unavailable => "Entrada de áudio indisponível".into(),
        CaptureError::UnknownStatus(code) => format!("Falha de captura (código {code})"),
        CaptureError::InvalidResponse => "Resposta inválida da captura de áudio".into(),
    }
}

#[cfg(target_os = "macos")]
impl CaptureSession for MacSession {
    fn stop(self: Box<Self>) -> Result<Option<Pcm>, String> {
        self.0
            .stop()
            .map(|pcm| {
                pcm.map(|pcm| Pcm {
                    samples: pcm.samples,
                    sample_rate: pcm.sample_rate,
                })
            })
            .map_err(capture_error)
    }

    fn cancel(self: Box<Self>) {
        self.0.cancel();
    }
}

#[cfg(target_os = "macos")]
impl AudioCapture for MacCapture {
    fn permission(&self) -> Result<CapturePermission, String> {
        use crate::macos_capture::{permission_status, Permission};
        permission_status()
            .map(|status| match status {
                Permission::Authorized => CapturePermission::Authorized,
                Permission::NotDetermined => CapturePermission::NotDetermined,
                Permission::DeniedOrRestricted => CapturePermission::Denied,
            })
            .map_err(capture_error)
    }

    fn request_permission(&mut self) -> Result<(), String> {
        crate::macos_capture::request_permission().map_err(capture_error)
    }

    fn start(&mut self) -> Result<Box<dyn CaptureSession>, String> {
        crate::macos_capture::Session::start()
            .map(|session| Box::new(MacSession(session)) as Box<dyn CaptureSession>)
            .map_err(capture_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    #[derive(Default)]
    struct Log {
        events: Mutex<Vec<String>>,
    }

    impl Log {
        fn push(&self, event: impl Into<String>) {
            self.events.lock().unwrap().push(event.into());
        }

        fn events(&self) -> Vec<String> {
            self.events.lock().unwrap().clone()
        }
    }

    struct FakeSession {
        log: Arc<Log>,
        pcm: Option<Pcm>,
    }

    impl CaptureSession for FakeSession {
        fn stop(self: Box<Self>) -> Result<Option<Pcm>, String> {
            self.log.push("capture.stop");
            Ok(self.pcm.clone())
        }

        fn cancel(self: Box<Self>) {
            self.log.push("capture.cancel");
        }
    }

    struct FakeCapture {
        log: Arc<Log>,
        permission: CapturePermission,
        pcm: Option<Pcm>,
    }

    impl AudioCapture for FakeCapture {
        fn permission(&self) -> Result<CapturePermission, String> {
            self.log.push("permission");
            Ok(self.permission)
        }

        fn request_permission(&mut self) -> Result<(), String> {
            self.log.push("request_permission");
            Ok(())
        }

        fn start(&mut self) -> Result<Box<dyn CaptureSession>, String> {
            self.log.push("capture.start");
            Ok(Box::new(FakeSession {
                log: self.log.clone(),
                pcm: self.pcm.clone(),
            }))
        }
    }

    enum Behavior {
        Text(&'static str),
        Fail(&'static str),
        /// Blocks until cancelled, like a long running engine.
        UntilCancelled(Arc<AtomicBool>),
    }

    struct FakeEngine {
        behavior: Behavior,
        seen: Arc<AtomicUsize>,
    }

    impl Transcriber for FakeEngine {
        fn transcribe(&self, pcm: &Pcm, cancel: &CancelToken) -> Result<String, TranscribeError> {
            self.seen.store(pcm.samples.len(), Ordering::SeqCst);
            match &self.behavior {
                Behavior::Text(text) => Ok((*text).to_owned()),
                Behavior::Fail(message) => Err(TranscribeError::Failed((*message).to_owned())),
                Behavior::UntilCancelled(started) => {
                    started.store(true, Ordering::SeqCst);
                    let until = Instant::now() + Duration::from_secs(10);
                    while !cancel.is_cancelled() && Instant::now() < until {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(TranscribeError::Cancelled)
                }
            }
        }
    }

    fn pcm() -> Option<Pcm> {
        Some(Pcm {
            samples: vec![0.1; 160],
            sample_rate: 16_000.0,
        })
    }

    fn dictation(
        permission: CapturePermission,
        engine: Result<Behavior, &'static str>,
        captured: Option<Pcm>,
    ) -> (LocalDictation, Arc<Log>, Arc<AtomicUsize>) {
        let log = Arc::new(Log::default());
        let seen = Arc::new(AtomicUsize::new(0));
        let engine_seen = seen.clone();
        let engine = Arc::new(Mutex::new(engine.map(Some)));
        let factory_log = log.clone();
        let local = LocalDictation::new(
            Box::new(FakeCapture {
                log: log.clone(),
                permission,
                pcm: captured,
            }),
            move |_config| {
                factory_log.push("engine.build");
                let behavior = engine
                    .lock()
                    .unwrap()
                    .as_mut()
                    .map_err(|message| (*message).to_owned())?
                    .take()
                    .expect("one engine per start");
                Ok(Arc::new(FakeEngine {
                    behavior,
                    seen: engine_seen.clone(),
                }) as Arc<dyn Transcriber>)
            },
        );
        (local, log, seen)
    }

    fn wait_for_result(local: &mut LocalDictation) -> Vec<(u64, Result<String, String>)> {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            let finished = local.poll();
            if !finished.is_empty() || Instant::now() > until {
                return finished;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn full_flow_captures_stops_transcribes_and_reports_by_id() {
        let (mut local, log, seen) = dictation(
            CapturePermission::Authorized,
            Ok(Behavior::Text("olá mundo")),
            pcm(),
        );
        local.start(7, &VoiceConfig::default()).unwrap();
        assert_eq!(
            log.events(),
            ["engine.build", "permission", "capture.start"]
        );
        assert!(local.poll().is_empty());
        local.stop(7).unwrap();
        assert_eq!(
            wait_for_result(&mut local),
            vec![(7, Ok("olá mundo".to_owned()))]
        );
        assert_eq!(seen.load(Ordering::SeqCst), 160);
        // The session is over: no second result, and a new one may start.
        assert!(local.poll().is_empty());
    }

    #[test]
    fn missing_model_fails_before_any_permission_or_microphone_access() {
        let (mut local, log, _) = dictation(
            CapturePermission::NotDetermined,
            Err("Modelo de voz não configurado"),
            pcm(),
        );
        let err = local.start(1, &VoiceConfig::default()).unwrap_err();
        assert!(err.0.contains("Modelo de voz não configurado"));
        assert_eq!(log.events(), ["engine.build"]);
    }

    #[test]
    fn permission_is_requested_only_when_undetermined_and_never_opens_the_input() {
        let (mut local, log, _) = dictation(
            CapturePermission::NotDetermined,
            Ok(Behavior::Text("x")),
            pcm(),
        );
        let err = local.start(1, &VoiceConfig::default()).unwrap_err();
        assert!(
            err.0.contains("Permissão de microfone solicitada"),
            "{err:?}"
        );
        assert_eq!(
            log.events(),
            ["engine.build", "permission", "request_permission"]
        );
        assert!(!log.events().iter().any(|event| event == "capture.start"));
    }

    #[test]
    fn denied_permission_explains_where_to_enable_it_without_prompting() {
        let (mut local, log, _) =
            dictation(CapturePermission::Denied, Ok(Behavior::Text("x")), pcm());
        let err = local.start(1, &VoiceConfig::default()).unwrap_err();
        assert!(
            err.0.contains("negada") && err.0.contains("Microfone"),
            "{err:?}"
        );
        assert!(!log
            .events()
            .iter()
            .any(|event| event == "request_permission" || event == "capture.start"));
    }

    #[test]
    fn cancelling_a_recording_discards_the_audio_without_transcribing() {
        let (mut local, log, seen) = dictation(
            CapturePermission::Authorized,
            Ok(Behavior::Text("nunca")),
            pcm(),
        );
        local.start(3, &VoiceConfig::default()).unwrap();
        local.cancel(99); // another session: ignored
        assert!(!log.events().iter().any(|event| event == "capture.cancel"));
        local.cancel(3);
        assert!(log.events().iter().any(|event| event == "capture.cancel"));
        assert!(!log.events().iter().any(|event| event == "capture.stop"));
        assert_eq!(seen.load(Ordering::SeqCst), 0);
        assert!(local.poll().is_empty());
    }

    #[test]
    fn cancelling_a_transcription_stops_the_engine_and_drops_the_result() {
        let started = Arc::new(AtomicBool::new(false));
        let (mut local, _, _) = dictation(
            CapturePermission::Authorized,
            Ok(Behavior::UntilCancelled(started.clone())),
            pcm(),
        );
        local.start(4, &VoiceConfig::default()).unwrap();
        local.stop(4).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while !started.load(Ordering::SeqCst) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let began = Instant::now();
        local.cancel(4);
        assert!(began.elapsed() < Duration::from_secs(5));
        assert!(local.poll().is_empty());
        // Idle again: a second dictation can start.
        assert!(local.active.is_none());
    }

    #[test]
    fn engine_failure_is_reported_and_frees_the_session() {
        let (mut local, _, _) = dictation(
            CapturePermission::Authorized,
            Ok(Behavior::Fail("modelo corrompido")),
            pcm(),
        );
        local.start(5, &VoiceConfig::default()).unwrap();
        local.stop(5).unwrap();
        assert_eq!(
            wait_for_result(&mut local),
            vec![(5, Err("modelo corrompido".to_owned()))]
        );
        assert!(local.active.is_none());
    }

    #[test]
    fn empty_capture_ends_the_session_with_a_message() {
        let (mut local, _, _) =
            dictation(CapturePermission::Authorized, Ok(Behavior::Text("x")), None);
        local.start(6, &VoiceConfig::default()).unwrap();
        assert_eq!(local.stop(6), Err("Nenhum áudio capturado".to_owned()));
        assert!(local.active.is_none());
    }

    #[test]
    fn only_one_dictation_at_a_time_and_stop_needs_the_live_id() {
        let (mut local, _, _) = dictation(
            CapturePermission::Authorized,
            Ok(Behavior::Text("x")),
            pcm(),
        );
        local.start(1, &VoiceConfig::default()).unwrap();
        assert!(local.start(2, &VoiceConfig::default()).is_err());
        assert!(local.stop(2).is_err());
        local.stop(1).unwrap();
        // Already transcribing: stopping again is refused and keeps the engine.
        assert!(local.stop(1).is_err());
        assert_eq!(wait_for_result(&mut local).len(), 1);
    }

    #[test]
    fn dropping_the_backend_releases_the_microphone() {
        let (mut local, log, _) = dictation(
            CapturePermission::Authorized,
            Ok(Behavior::Text("x")),
            pcm(),
        );
        local.start(1, &VoiceConfig::default()).unwrap();
        drop(local);
        assert!(log.events().iter().any(|event| event == "capture.cancel"));
    }
}
