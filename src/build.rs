use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const MAX_LINES: usize = 5000;

#[derive(Clone)]
pub struct BuildJob {
    lines: Arc<Mutex<Vec<String>>>,
    running: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
}

impl BuildJob {
    /// Run the commands in order, streaming their stdout/stderr into a buffer.
    /// Stops at the first failing command so qmake errors do not fall through
    /// to a confusing make run.
    pub fn start(commands: Vec<Command>) -> Self {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let running = Arc::new(AtomicBool::new(true));
        let failed = Arc::new(AtomicBool::new(false));

        let sink = lines.clone();
        let running_flag = running.clone();
        let failed_flag = failed.clone();
        thread::spawn(move || {
            for mut cmd in commands {
                let mut label = cmd.get_program().to_string_lossy().to_string();
                for arg in cmd.get_args() {
                    label.push(' ');
                    label.push_str(&arg.to_string_lossy());
                }
                push(&sink, label);

                let spawned = cmd
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn();
                let mut child = match spawned {
                    Ok(child) => child,
                    Err(err) => {
                        push(&sink, format!("Не удалось запустить: {err}"));
                        failed_flag.store(true, Ordering::SeqCst);
                        break;
                    }
                };

                let stderr_thread = child.stderr.take().map(|pipe| {
                    let sink = sink.clone();
                    thread::spawn(move || read_lines(pipe, sink))
                });
                if let Some(stdout) = child.stdout.take() {
                    read_lines(stdout, sink.clone());
                }
                if let Some(handle) = stderr_thread {
                    let _ = handle.join();
                }

                match child.wait() {
                    Ok(status) if status.success() => {}
                    Ok(status) => {
                        push(&sink, format!("Процесс завершился: {status}"));
                        failed_flag.store(true, Ordering::SeqCst);
                        break;
                    }
                    Err(err) => {
                        push(&sink, format!("Ошибка ожидания процесса: {err}"));
                        failed_flag.store(true, Ordering::SeqCst);
                        break;
                    }
                }
            }
            running_flag.store(false, Ordering::SeqCst);
        });

        Self {
            lines,
            running,
            failed,
        }
    }

    pub fn lines(&self) -> Vec<String> {
        self.lines.lock().map(|v| v.clone()).unwrap_or_default()
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::SeqCst)
    }
}

fn read_lines(pipe: impl Read, sink: Arc<Mutex<Vec<String>>>) {
    let mut reader = BufReader::new(pipe);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf);
                push(&sink, line.trim_end_matches(['\r', '\n']).to_owned());
            }
            Err(_) => break,
        }
    }
}

fn push(sink: &Arc<Mutex<Vec<String>>>, line: String) {
    if let Ok(mut lines) = sink.lock() {
        if lines.len() >= MAX_LINES {
            lines.drain(0..1000);
        }
        lines.push(line);
    }
}

/// A long-lived preview process (qmlpreview / qml) whose output is streamed
/// into the console and which can be stopped from the UI.
pub struct PreviewJob {
    lines: Arc<Mutex<Vec<String>>>,
    running: Arc<AtomicBool>,
    child: Arc<Mutex<Child>>,
}

impl PreviewJob {
    pub fn start(mut cmd: Command) -> std::io::Result<Self> {
        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let lines = Arc::new(Mutex::new(Vec::new()));

        if let Some(pipe) = stdout {
            let sink = lines.clone();
            thread::spawn(move || read_lines(pipe, sink));
        }
        if let Some(pipe) = stderr {
            let sink = lines.clone();
            thread::spawn(move || read_lines(pipe, sink));
        }

        let child = Arc::new(Mutex::new(child));
        let running = Arc::new(AtomicBool::new(true));
        let waiter_child = child.clone();
        let waiter_running = running.clone();
        let waiter_lines = lines.clone();
        thread::spawn(move || {
            loop {
                let status = {
                    let mut child = waiter_child.lock().expect("preview child poisoned");
                    child.try_wait()
                };
                match status {
                    Ok(Some(status)) => {
                        push(&waiter_lines, format!("Предпросмотр завершён: {status}"));
                        break;
                    }
                    Ok(None) => thread::sleep(Duration::from_millis(80)),
                    Err(err) => {
                        push(&waiter_lines, format!("Ошибка предпросмотра: {err}"));
                        break;
                    }
                }
            }
            waiter_running.store(false, Ordering::SeqCst);
        });

        Ok(Self {
            lines,
            running,
            child,
        })
    }

    pub fn lines(&self) -> Vec<String> {
        self.lines.lock().map(|v| v.clone()).unwrap_or_default()
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn stop(&self) {
        let pid = if let Ok(mut child) = self.child.lock() {
            let pid = child.id();
            let _ = child.kill();
            pid
        } else {
            return;
        };
        // qmlpreview launches the previewed app as its child; /T takes it down too.
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn streams_command_output() {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "echo frame-build"]);
        let job = BuildJob::start(vec![cmd]);
        let deadline = Instant::now() + Duration::from_secs(5);
        while job.is_running() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!job.is_running());
        assert!(!job.failed());
        assert!(job.lines().iter().any(|l| l.contains("frame-build")));
    }

    #[test]
    fn preview_streams_output() {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "echo preview-line"]);
        let job = PreviewJob::start(cmd).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while job.is_running() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!job.is_running());
        assert!(job.lines().iter().any(|l| l.contains("preview-line")));
    }
}
