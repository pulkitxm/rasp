use std::path::Path;
use std::process::{Command, Output};

const ASKED: [&str; 4] = ["offline mode", "--offline", "net.offline", "dns error"];

pub(super) fn command(program: &Path, online: bool) -> Command {
    let mut command = Command::new(program);
    if !online {
        _ = command
            .env("CARGO_NET_OFFLINE", "true")
            .env("RUSTUP_AUTO_INSTALL", "0");
    }
    command
}

pub(super) fn hint(output: &Output, online: bool) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let advice = stderr
        .lines()
        .find_map(|line| line.strip_prefix("help: run `rustup "));
    if let Some(advice) = advice {
        return format!("; run `rustup {advice}");
    }
    if !online && ASKED.iter().any(|told| stderr.contains(told)) {
        return "; rasp lint runs cargo offline, so run `cargo fetch` first or pass --online"
            .to_owned();
    }
    String::new()
}
