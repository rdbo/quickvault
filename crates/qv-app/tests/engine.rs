// SPDX-License-Identifier: AGPL-3.0-or-later

//! Real engine ingress/CSP tests use only synthetic values and a private X server.
#![cfg(feature = "validation")]
// Test fixture setup failures must fail the test; all values are synthetic.
#![allow(clippy::expect_used)]
use std::{
    io::BufRead,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
struct Child(std::process::Child);
impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
// 0012 §1: Webview exposure
#[test]
fn webview_exposure_real_engine_rejects_active_content_and_privileged_routes() {
    run(env!("CARGO_BIN_EXE_qv-boundary-harness"));
}
// 0012 §1: Ambiguous trust boundary
#[test]
fn real_shared_screens_create_confirm_lock_unlock_and_recover() {
    run(env!("CARGO_BIN_EXE_qv-flow-harness"));
}
// 0012 §1: Ambiguous trust boundary
#[cfg(target_os = "linux")]
#[test]
fn real_linux_services_run_the_shared_local_flows() {
    run_with_platform(env!("CARGO_BIN_EXE_qv-flow-harness"), true);
}
fn run(binary: &str) {
    run_with_platform(binary, false);
}
fn run_with_platform(binary: &str, real_linux: bool) {
    let path = std::env::var_os("QV_TEST_XVFB").unwrap_or_else(|| "Xvfb".into());
    let mut server = Child(
        Command::new(path)
            .args([
                "-displayfd",
                "1",
                "-screen",
                "0",
                "1280x1000x24",
                "-nolisten",
                "tcp",
                "-ac",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("private Xvfb required"),
    );
    let stdout = server.0.stdout.take().expect("fixture stdout");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut display = String::new();
        let result = std::io::BufReader::new(stdout).read_line(&mut display);
        let _ = tx.send((result, display));
    });
    let (result, display) = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("Xvfb startup deadline");
    result.expect("Xvfb display");
    let mut harness = Child(
        Command::new(binary)
            .env("DISPLAY", format!(":{}", display.trim()))
            // Compositing as in a desktop session: with it off, WebKitGTK can
            // freeze while recording video, and the app then offers no video
            // (WEBKIT.md W14).
            .env("WEBKIT_DISABLE_COMPOSITING_MODE", "0")
            // WebKit's synthetic camera and microphone (plan 0075).
            .env("QV_TEST_MOCK_CAPTURE", "1")
            .env(
                "QV_TEST_REAL_LINUX_PLATFORM",
                if real_linux { "1" } else { "0" },
            )
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("synthetic engine harness"),
    );
    // Keep only the harness's own report lines (which stage failed), all
    // about synthetic values. The pipe is read to its end (lossily), so
    // engine noise never fills it and the harness's writes never fail.
    let mut stderr = std::io::BufReader::new(harness.0.stderr.take().expect("harness stderr"));
    let kept = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let reader = {
        let kept = kept.clone();
        std::thread::spawn(move || {
            let mut line = Vec::new();
            while matches!(stderr.read_until(b'\n', &mut line), Ok(n) if n > 0) {
                let text = String::from_utf8_lossy(&line);
                let text = text.trim_end();
                if (text.starts_with("synthetic ") || text.starts_with("boundary harness"))
                    && let Ok(mut k) = kept.lock()
                    && k.len() < 32
                {
                    k.push(text.to_owned());
                }
                line.clear();
            }
        })
    };
    let end = Instant::now() + Duration::from_secs(250);
    loop {
        if let Some(status) = harness.0.try_wait().expect("harness wait") {
            // Engine helpers may hold the pipe a moment after the harness.
            let wait = Instant::now() + Duration::from_secs(2);
            while !reader.is_finished() && Instant::now() < wait {
                std::thread::sleep(Duration::from_millis(20));
            }
            let report = kept.lock().map(|k| k.join("; ")).unwrap_or_default();
            assert!(status.success(), "synthetic engine checks failed: {report}");
            break;
        }
        assert!(Instant::now() < end, "engine deadline");
        std::thread::sleep(Duration::from_millis(50));
    }
}
