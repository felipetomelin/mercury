use super::*;
use std::os::unix::fs::PermissionsExt;

struct ProbeFixture(PathBuf);

impl ProbeFixture {
    fn new(script: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "mercury-probe-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let program = root.join("probe");
        std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self(root)
    }

    fn program(&self) -> PathBuf {
        self.0.join("probe")
    }
}

impl Drop for ProbeFixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn timed_out_probe_bounds_descendant_stdout_drain() {
    let fixture = ProbeFixture::new("/bin/sleep 8 &\nwait");
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    assert!(probe(&fixture.program(), &["--help"], 4096, &cancel).is_err());
    assert!(
        start.elapsed() < Duration::from_secs(7),
        "timeout waited for descendant stdout"
    );
}

#[test]
fn cancelled_probe_bounds_descendant_stdout_drain() {
    let fixture = ProbeFixture::new("/bin/sleep 3 &\nwait");
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(100));
            cancel.store(true, Ordering::Relaxed);
        });
        assert!(probe(&fixture.program(), &["--help"], 4096, &cancel).is_err());
    });
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "cancellation waited for descendant stdout"
    );
}

#[test]
fn exited_probe_does_not_wait_for_descendant_stdout() {
    let fixture = ProbeFixture::new("/bin/sleep 3 &\nprintf 'fixture-version\\n'\nexit 0");
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    let output = probe(&fixture.program(), &["--version"], 4096, &cancel).unwrap();
    assert_eq!(output, "fixture-version");
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "probe waited for descendant stdout"
    );
}
