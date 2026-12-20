use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Deserialize)]
pub struct Program {
    path: PathBuf,
    arguments: Vec<String>,
    timeout: u64,
}

enum Event {
    Output(Vec<u8>),
    Error(Vec<u8>),
    Finished,
    Cancelled,
    ReadError(io::Error),
}

fn drain(
    mut stream: impl Read + Send + 'static,
    destination: fn(Vec<u8>) -> Event,
    sender: SyncSender<Event>,
) {
    thread::spawn(move || {
        let mut buffer = [0; 32768];
        loop {
            let event = match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => destination(buffer[..count].to_owned()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    let _ = sender.send(Event::ReadError(error));
                    return;
                }
            };
            if sender.send(event).is_err() {
                return;
            }
        }
        let _ = sender.send(Event::Finished);
    });
}

impl Program {
    pub fn execute(self) -> io::Result<Value> {
        let executable = self
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !self.path.is_absolute()
            || !matches!(executable.as_str(), "adb.exe" | "aapt.exe" | "gradle.bat")
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected the absolute path to adb.exe, aapt.exe or gradle.bat",
            ));
        }
        if executable == "gradle.bat"
            && (self.arguments.len() != 3
                || self.arguments[0] != "-g"
                || self.arguments[2] != "--stop")
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Unsupported Gradle action",
            ));
        }
        let mut command = Command::new(&self.path);
        command.args(self.arguments);
        let (sender, receiver) = mpsc::sync_channel(8);
        // The UI keeps stdin open after the JSON line. On close or cancellation it releases
        // the pipe, so the tool can stop its own adb request even if the UI has exited.
        let cancellation = sender.clone();
        thread::spawn(move || {
            let _ = io::stdin().read(&mut [0u8]);
            let _ = cancellation.send(Event::Cancelled);
        });
        run(
            &mut command,
            Duration::from_secs(self.timeout),
            sender,
            receiver,
            &mut io::stdout().lock(),
        )
    }
}

fn run(
    command: &mut Command,
    timeout: Duration,
    sender: SyncSender<Event>,
    receiver: mpsc::Receiver<Event>,
    output: &mut impl Write,
) -> io::Result<Value> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    drain(child.stdout.take().unwrap(), Event::Output, sender.clone());
    drain(child.stderr.take().unwrap(), Event::Error, sender);
    let start = Instant::now();
    let mut timed_out = false;
    let mut error_text = Vec::new();
    let mut finished = 0usize;
    let mut exited = None;
    let mut exit_code = -1;
    let result = (|| -> io::Result<()> {
        loop {
            if exited.is_none() {
                if let Some(status) = child.try_wait()? {
                    exited = Some(Instant::now());
                    exit_code = status.code().unwrap_or(-1);
                } else if timed_out || start.elapsed() >= timeout {
                    timed_out = true;
                    child.kill()?;
                    exit_code = child.wait()?.code().unwrap_or(-1);
                    exited = Some(Instant::now());
                }
            }
            // A newly started adb daemon occasionally inherits an open stdout handle.
            if let Some(time) = exited {
                if finished == 2 || time.elapsed() >= Duration::from_secs(2) {
                    break;
                }
            }
            match receiver.recv_timeout(Duration::from_millis(20)) {
                Ok(Event::Output(bytes)) => output.write_all(&bytes)?,
                Ok(Event::Error(bytes)) => error_text.extend(bytes),
                Ok(Event::Finished) => finished += 1,
                Ok(Event::Cancelled) => {
                    if exited.is_none() {
                        timed_out = true;
                    }
                }
                Ok(Event::ReadError(error)) => return Err(error),
                Err(RecvTimeoutError::Timeout) => (),
                Err(RecvTimeoutError::Disconnected) => thread::sleep(Duration::from_millis(10)),
            }
        }
        output.flush()
    })();
    if result.is_err() && exited.is_none() && child.kill().is_ok() {
        let _ = child.wait();
    }
    result?;
    Ok(
        json!({"ExitCode":exit_code,"TimedOut":timed_out,"TimeoutSeconds":timeout.as_secs(),"Error":String::from_utf8_lossy(&error_text)}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_fixture() {
        match std::env::var("DESKTOP_ANDROID_TEST_CHILD").as_deref() {
            Ok("delay") => thread::sleep(Duration::from_secs(10)),
            Ok("1") => (),
            _ => return,
        }
        io::stdout().write_all(&[0x89, 0, 10, 0xff]).unwrap();
        io::stderr().write_all(b"test diagnostic").unwrap();
    }

    #[test]
    fn timeouts_and_cancellation_end_the_request() {
        for cancelled in [false, true] {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command
                .args(["--exact", "runner::tests::child_fixture", "--nocapture"])
                .env("DESKTOP_ANDROID_TEST_CHILD", "delay");
            let (sender, receiver) = mpsc::sync_channel(8);
            let timeout = if cancelled {
                sender.send(Event::Cancelled).unwrap();
                Duration::from_secs(15)
            } else {
                Duration::from_millis(40)
            };
            let start = Instant::now();
            let status = run(&mut command, timeout, sender, receiver, &mut Vec::new()).unwrap();
            assert!(start.elapsed() < Duration::from_secs(5));
            assert_eq!(status["TimedOut"], true);
        }
    }

    #[test]
    fn raw_output_and_diagnostics_are_separate() {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "runner::tests::child_fixture", "--nocapture"])
            .env("DESKTOP_ANDROID_TEST_CHILD", "1");
        let (sender, receiver) = mpsc::sync_channel(8);
        let mut bytes = Vec::new();
        let status = run(
            &mut command,
            Duration::from_secs(10),
            sender,
            receiver,
            &mut bytes,
        )
        .unwrap();
        assert_eq!(status["ExitCode"], 0);
        assert!(bytes.windows(4).any(|part| part == [0x89, 0, 10, 0xff]));
        assert!(status["Error"]
            .as_str()
            .unwrap()
            .contains("test diagnostic"));
    }
}
