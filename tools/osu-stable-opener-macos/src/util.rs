//! Shared command helpers: bounded execution with log capture.

use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct BoundedResult {
    pub status: Option<ExitStatus>,
    pub timed_out: bool,
    pub duration: Duration,
}

/// Run a command with stdout/stderr redirected to `log_path`, enforcing a
/// bounded timeout. On timeout the child is killed (and reaped).
pub fn run_bounded(
    cmd: &mut Command,
    log_path: &Path,
    timeout: Duration,
) -> std::io::Result<BoundedResult> {
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)?;
    let err = file.try_clone()?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::from(file))
        .stderr(Stdio::from(err));
    let start = Instant::now();
    let mut child = cmd.spawn()?;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(BoundedResult {
                status: Some(status),
                timed_out: false,
                duration: start.elapsed(),
            });
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let status = child.wait().ok();
            return Ok(BoundedResult {
                status,
                timed_out: true,
                duration: start.elapsed(),
            });
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Run a read-only capture command with a timeout; returns stdout on success.
pub fn capture(cmd: &mut Command, timeout: Duration) -> Option<String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let out = child.wait_with_output().ok()?;
                if status.success() {
                    return Some(String::from_utf8_lossy(&out.stdout).into_owned());
                }
                return None;
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_success_and_timeout() {
        let mut ok = Command::new("sh");
        ok.args(["-c", "printf hello"]);
        assert_eq!(
            capture(&mut ok, Duration::from_secs(5)).as_deref(),
            Some("hello")
        );
        let mut slow = Command::new("sleep");
        slow.arg("5");
        assert!(capture(&mut slow, Duration::from_millis(100)).is_none());
    }

    #[test]
    fn bounded_command_writes_log_and_times_out() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("log.txt");
        let mut ok = Command::new("sh");
        ok.args(["-c", "echo hi"]);
        let res = run_bounded(&mut ok, &log, Duration::from_secs(5)).unwrap();
        assert!(!res.timed_out);
        assert!(res.status.unwrap().success());
        assert!(std::fs::read_to_string(&log).unwrap().contains("hi"));
        let mut slow = Command::new("sleep");
        slow.arg("5");
        let res = run_bounded(&mut slow, &log, Duration::from_millis(100)).unwrap();
        assert!(res.timed_out);
    }
}
