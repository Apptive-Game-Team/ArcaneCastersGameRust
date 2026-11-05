//! 단일 thread 오프라인 엔진에서만 현재 프로세스의 COW 상태를 분기합니다.

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

const MAX_RESPONSE_BYTES: u64 = 64 * 1024 * 1024;
const IPC_TIMEOUT: Duration = Duration::from_secs(10);

struct Child(libc::pid_t);

impl Child {
    fn wait(&mut self) -> Result<i32, String> {
        loop {
            let mut status = 0;
            // 이 guard가 만든 PID만 기다리며 성공한 wait 이후에는 다시 사용하지 않습니다.
            let result = unsafe { libc::waitpid(self.0, &mut status, 0) };
            if result == self.0 {
                self.0 = 0;
                return Ok(status);
            }
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() != Some(libc::EINTR) {
                if error.raw_os_error() == Some(libc::ECHILD) {
                    self.0 = 0;
                }
                return Err(format!("branch wait failed: {error}"));
            }
        }
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        if self.0 > 0 {
            // timeout과 파싱 실패에서도 소유한 자식만 종료하고 zombie를 회수합니다.
            unsafe { libc::kill(self.0, libc::SIGKILL) };
            let _ = self.wait();
        }
    }
}

pub fn run(action: impl FnOnce() -> Result<Value, String>) -> Result<Value, String> {
    let threads = std::fs::read_dir("/proc/self/task")
        .map_err(|error| format!("cannot verify fork thread count: {error}"))?
        .count();
    if threads != 1 {
        return Err("fork requires a single-threaded offline engine".into());
    }
    let (mut parent_stream, mut child_stream) =
        UnixStream::pair().map_err(|error| format!("branch IPC creation failed: {error}"))?;
    for stream in [&parent_stream, &child_stream] {
        stream
            .set_read_timeout(Some(IPC_TIMEOUT))
            .map_err(|error| format!("branch IPC timeout setup failed: {error}"))?;
        stream
            .set_write_timeout(Some(IPC_TIMEOUT))
            .map_err(|error| format!("branch IPC timeout setup failed: {error}"))?;
    }
    let parent_pid = unsafe { libc::getpid() };
    // 이 실행기는 서버나 비동기 runtime에서 사용하지 않습니다. 다른 thread가 없고,
    // 호출 시 엔진의 RefCell borrow가 끝난 경계에서만 fork하므로 잠금 소유자가 사라지지 않습니다.
    // Rc·콜백·RNG·예약 효과를 포함한 전체 상태는 OS가 COW로 보존합니다.
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        return Err(format!(
            "branch fork failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    if pid == 0 {
        drop(parent_stream);
        // 부모가 강제 종료되면 자식도 종료합니다. prctl 전에 부모가 죽은 경쟁도 검사합니다.
        let armed = unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) } == 0;
        if !armed || unsafe { libc::getppid() } != parent_pid {
            unsafe { libc::_exit(70) };
        }
        let response = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(action)) {
            Ok(Ok(value)) => value,
            Ok(Err(error)) => json!({"error": error}),
            Err(_) => json!({"error": "branch simulation panicked"}),
        };
        let written = serde_json::to_writer(&mut child_stream, &response)
            .map_err(std::io::Error::other)
            .and_then(|()| child_stream.flush())
            .is_ok();
        // 상속받은 부모 stdio와 Rc 그래프의 destructor를 실행하거나 stdout을 flush하지 않습니다.
        unsafe { libc::_exit(if written { 0 } else { 74 }) };
    }
    drop(child_stream);
    let mut child = Child(pid);
    let mut bytes = Vec::new();
    (&mut parent_stream)
        .take(MAX_RESPONSE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("branch IPC read failed: {error}"))?;
    if bytes.len() as u64 > MAX_RESPONSE_BYTES {
        return Err("branch response exceeds size limit".into());
    }
    let status = child.wait()?;
    if !libc::WIFEXITED(status) || libc::WEXITSTATUS(status) != 0 {
        return Err(format!("branch child exited unsuccessfully: {status}"));
    }
    let response: Value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("invalid branch IPC response: {error}"))?;
    if let Some(error) = response.get("error").and_then(Value::as_str) {
        return Err(error.to_owned());
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_a_multithreaded_host_before_forking() {
        // Rust test harness의 main/test thread가 있는 프로세스에서는 분기를 거부해야 합니다.
        assert_eq!(
            super::run(|| Ok(serde_json::Value::Null)).unwrap_err(),
            "fork requires a single-threaded offline engine"
        );
    }
}
