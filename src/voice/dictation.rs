//! Port the TUI uses for dictation. Everything behind it (capture, local
//! transcription, files) lives in `local_dictation` and `engine`.

use crate::config::VoiceConfig;

/// Why dictation cannot start. The text is shown to the user as is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DictationUnavailable(pub(crate) String);

/// One dictation at a time, identified by an opaque id owned by the caller.
pub(crate) trait DictationBackend {
    fn start(&mut self, id: u64, config: &VoiceConfig) -> Result<(), DictationUnavailable>;
    /// Stops capture and begins transcription; the result arrives via `poll`.
    fn stop(&mut self, id: u64) -> Result<(), String>;
    /// Discards audio and any pending result for `id`.
    fn cancel(&mut self, id: u64);
    /// Finished transcriptions, possibly for sessions the caller has dropped.
    fn poll(&mut self) -> Vec<(u64, Result<String, String>)>;
}
