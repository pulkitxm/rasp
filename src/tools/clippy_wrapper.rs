use std::ffi::OsString;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus, Stdio};

use serde::Deserialize;

const DRIVER: &str = "RASP_CLIPPY_DRIVER";

fn driver() -> Option<PathBuf> {
    let name = |tool: &str| format!("{tool}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.join(name("cargo-clippy")).is_file())
        .map(|dir| dir.join(name("clippy-driver")))
        .find(|driver| driver.is_file())
}

pub(crate) fn past_denied_lints(cargo: &Path) -> Option<Command> {
    let mut command = Command::new(cargo);
    _ = command
        .arg("check")
        .env("RUSTC_WORKSPACE_WRAPPER", std::env::current_exe().ok()?)
        .env("RUSTC_WRAPPER", "")
        .env(DRIVER, driver()?);
    Some(command)
}

pub(crate) fn compile_error(code: Option<&str>) -> bool {
    code.is_none_or(|code| {
        code == "long_running_const_eval"
            || code
                .strip_prefix('E')
                .is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

#[derive(Deserialize)]
struct Line {
    level: Option<String>,
    #[serde(default)]
    message: String,
    code: Option<Code>,
}

#[derive(Deserialize)]
struct Code {
    code: String,
}

#[derive(Default)]
struct Errors {
    lints: usize,
    others: usize,
}

impl Errors {
    fn count(&mut self, line: &Line) {
        let level = line.level.as_deref().unwrap_or_default();
        if !level.starts_with("error") || line.message.starts_with("aborting due to") {
            return;
        }
        if compile_error(line.code.as_ref().map(|code| code.code.as_str())) {
            self.others += 1;
        } else {
            self.lints += 1;
        }
    }
}

fn compile(
    driver: &Path,
    args: &[OsString],
    mut shown: impl FnMut(Option<&Line>) -> bool,
) -> std::io::Result<ExitStatus> {
    let mut child = Command::new(driver)
        .args(args)
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(pipe) = child.stderr.take() {
        let mut lines = BufReader::new(pipe);
        let mut line = Vec::new();
        while lines.read_until(b'\n', &mut line)? > 0 {
            if shown(serde_json::from_slice(&line).ok().as_ref()) {
                std::io::stderr().lock().write_all(&line)?;
            }
            line.clear();
        }
    }
    child.wait()
}

fn compile_past_denied_lints(
    driver: &Path,
    mut args: Vec<OsString>,
) -> std::io::Result<ExitStatus> {
    let mut errors = Errors::default();
    let status = compile(driver, &args, |line| {
        if let Some(line) = line {
            errors.count(line);
        }
        true
    })?;
    if status.code() != Some(1) || errors.lints == 0 || errors.others > 0 {
        return Ok(status);
    }
    args.push("--cap-lints=warn".into());
    compile(driver, &args, |line| {
        line.is_none_or(|line| line.level.is_none())
    })
}

pub(crate) fn run() -> Option<ExitCode> {
    let driver = std::env::var_os(DRIVER)?;
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if Path::new(args.first()?).file_stem()? != "rustc" {
        return None;
    }
    let code = compile_past_denied_lints(Path::new(&driver), args)
        .ok()
        .and_then(|status| status.code())
        .and_then(|code| u8::try_from(code).ok());
    Some(ExitCode::from(code.unwrap_or(u8::MAX)))
}
