//! `LocalLauncherProcessTest`: the built `ac-game` binary run as the desktop client runs it, a
//! child process controlled over stdin and stdout.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const STARTUP_LIMIT: Duration = Duration::from_secs(60);
const PROTOCOL_TYPES: [&str; 4] = ["ready", "error", "matchStats", "matchResult"];
const TOKEN: &str = "5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a";
const WRONG_TOKEN: &str = "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";

struct LocalProcess {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    all_lines: Arc<Mutex<Vec<String>>>,
    directory: PathBuf,
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/local/static.json")
}

fn directory(name: &str) -> PathBuf {
    let directory =
        std::env::temp_dir().join(format!("ac-local-process-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

impl LocalProcess {
    fn spawn(directory: PathBuf) -> LocalProcess {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ac-game"))
            .arg("--spring.profiles.active=local")
            .env_remove("SPRING_PROFILES_ACTIVE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(
                std::fs::File::create(directory.join("stderr.log")).unwrap(),
            ))
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, lines) = channel();
        let all_lines = Arc::new(Mutex::new(Vec::new()));
        let recorded = all_lines.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else {
                    return;
                };
                recorded.lock().unwrap().push(line.clone());
                let _ = sender.send(line);
            }
        });
        LocalProcess {
            stdin: child.stdin.take(),
            child,
            lines,
            all_lines,
            directory,
        }
    }

    /// Spawns the binary and writes the init line.
    fn start(directory: PathBuf, static_data: &Path) -> LocalProcess {
        let mut process = LocalProcess::spawn(directory);
        let init = json!({
            "type": "init",
            "token": TOKEN,
            "dataDir": process.directory.join("data"),
            "staticDataPath": static_data,
        });
        process.write_line(&init.to_string());
        process
    }

    fn write_line(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().unwrap();
        stdin.write_all(format!("{line}\n").as_bytes()).unwrap();
        stdin.flush().unwrap();
    }

    fn close_stdin(&mut self) {
        self.stdin = None;
    }

    fn next_line(&self) -> Value {
        match self.lines.recv_timeout(STARTUP_LIMIT) {
            Ok(line) => serde_json::from_str(&line).unwrap(),
            Err(RecvTimeoutError::Timeout) => panic!("no stdout line within {STARTUP_LIMIT:?}"),
            Err(RecvTimeoutError::Disconnected) => panic!("stdout closed without a line"),
        }
    }

    /// The exit status, if the process exits within `limit`.
    fn wait_for(&mut self, limit: Duration) -> Option<i32> {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }

    // The reader thread may still be copying the last line after the process exited.
    fn drained_lines(&self) -> Vec<String> {
        std::thread::sleep(Duration::from_millis(200));
        self.all_lines.lock().unwrap().clone()
    }

    fn assert_only_protocol_lines(&self) {
        for line in self.drained_lines() {
            let node: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("{line}"));
            assert!(node.is_object(), "{line}");
            assert!(
                PROTOCOL_TYPES.contains(&node["type"].as_str().unwrap_or_default()),
                "{line}"
            );
        }
    }
}

impl Drop for LocalProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

async fn post_session(port: u16, token: Option<&str>) -> u16 {
    let mut request = reqwest::Client::new()
        .post(format!("http://127.0.0.1:{port}/api/local/sessions"))
        .header("Content-Type", "application/json")
        .body(r#"{"sessionId":"local-x","type":"PRACTICE"}"#);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    request.send().await.unwrap().status().as_u16()
}

#[tokio::test(flavor = "multi_thread")]
async fn ready_serves_requests_and_end_of_input_exits() {
    let mut process = LocalProcess::start(directory("ready"), &fixture());

    let ready = process.next_line();
    assert_eq!(ready["type"], "ready", "{ready}");
    let port = ready["port"].as_u64().unwrap() as u16;
    assert!(port > 0);
    assert!(!ready["serverVersion"].as_str().unwrap().is_empty());
    assert_eq!(ready["schemaVersion"], 1);
    let fixture_json: Value =
        serde_json::from_str(&std::fs::read_to_string(fixture()).unwrap()).unwrap();
    assert_eq!(ready["staticVersion"], fixture_json["staticVersion"]);

    let health = reqwest::get(format!("http://127.0.0.1:{port}/healthcheck"))
        .await
        .unwrap();
    assert_eq!(health.status(), 200);
    // On Windows the process may write only under dataDir (low integrity, see LocalLauncher).
    assert!(process.directory.join("data/tmp").is_dir());
    // Every log line went to dataDir/logs, none to stdout.
    assert!(
        process
            .directory
            .join("data/logs/local-server.log")
            .is_file()
    );

    assert!((400..500).contains(&post_session(port, Some(WRONG_TOKEN)).await));
    assert!((400..500).contains(&post_session(port, None).await));

    let accepted =
        tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws?token={TOKEN}")).await;
    assert!(accepted.is_ok());
    drop(accepted);
    let refused =
        tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws?token={WRONG_TOKEN}"))
            .await;
    assert!(refused.is_err());

    let closed_at = Instant::now();
    process.close_stdin();
    assert_eq!(
        process.wait_for(Duration::from_secs(5)),
        Some(0),
        "exits within 5 s of end of input"
    );
    assert!(closed_at.elapsed() < Duration::from_secs(5));
    process.assert_only_protocol_lines();
}

#[test]
fn shutdown_command_exits() {
    let mut process = LocalProcess::start(directory("shutdown"), &fixture());
    assert_eq!(process.next_line()["type"], "ready");

    process.write_line(r#"{"type":"shutdown"}"#);

    assert_eq!(process.wait_for(Duration::from_secs(10)), Some(0));
    process.assert_only_protocol_lines();
}

#[test]
fn startup_failure_writes_one_error_line() {
    let directory = directory("failure");
    let unsupported = directory.join("static-v2.json");
    std::fs::write(
        &unsupported,
        r#"{"schemaVersion":2,"staticVersion":"v","tables":{}}"#,
    )
    .unwrap();
    let mut process = LocalProcess::start(directory, &unsupported);

    assert_eq!(process.wait_for(STARTUP_LIMIT), Some(1));
    let lines = process.drained_lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let error: Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(error["type"], "error");
    assert!(
        error["reason"]
            .as_str()
            .unwrap()
            .contains("schemaVersion 2"),
        "{error}"
    );
}

#[test]
fn end_of_input_before_init_is_an_error() {
    let mut process = LocalProcess::spawn(directory("no-init"));
    process.close_stdin();

    assert_eq!(process.wait_for(Duration::from_secs(30)), Some(1));
    let lines = process.drained_lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let error: Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(error["type"], "error");
}
