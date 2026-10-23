use std::process::Command;

fn main() {
    // 저장소가 없는 배포 빌드는 unknown으로 표시하여 정책 연결을 허용하지 않습니다.
    let revision = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|value| value.trim().to_owned())
        .filter(|value| value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=AC_BASE_REVISION={revision}");
}
