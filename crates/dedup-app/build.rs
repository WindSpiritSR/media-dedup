use std::process::Command;

fn resolve_git_tag_version() -> Option<String> {
    let output = Command::new("git")
        .args(["describe", "--tags", "--exact-match"])
        .output()
        .ok()?;
    if output.status.success() {
        let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !raw.is_empty() {
            return Some(raw.strip_prefix('v').unwrap_or(&raw).to_string());
        }
    }

    let output = Command::new("git")
        .args(["describe", "--tags", "--abbrev=0"])
        .output()
        .ok()?;
    if output.status.success() {
        let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !raw.is_empty() {
            return Some(raw.strip_prefix('v').unwrap_or(&raw).to_string());
        }
    }

    None
}

fn main() {
    println!("cargo:rerun-if-env-changed=DEDUP_APP_VERSION");
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../.git/refs/tags");

    let version = std::env::var("DEDUP_APP_VERSION")
        .ok()
        .map(|v| v.trim().strip_prefix('v').unwrap_or(v.trim()).to_string())
        .filter(|v| !v.is_empty())
        .or_else(resolve_git_tag_version)
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());

    println!("cargo:rustc-env=APP_VERSION={version}");
}
