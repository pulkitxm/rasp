use std::fs::File;
use std::io::Write as _;
use std::process::Command;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use serde::Serialize;

const FILE: &str = "RASP_TIMINGS";

struct Log {
    file: Mutex<File>,
    opened: Instant,
}

#[derive(Serialize)]
struct Line<'a> {
    kind: &'a str,
    name: &'a str,
    start_ms: u128,
    ms: u128,
    args: usize,
    last: &'a str,
}

fn log() -> Option<&'static Log> {
    static LOG: OnceLock<Option<Log>> = OnceLock::new();
    LOG.get_or_init(|| {
        let path = std::env::var_os(FILE).filter(|path| !path.is_empty())?;
        let opened = File::options().create(true).append(true).open(&path);
        let file = opened
            .inspect_err(|error| {
                let path = path.display();
                drop(writeln!(
                    rasp_write::stderr(),
                    "warning: {FILE} cannot write {path}: {error}"
                ));
            })
            .ok()?;
        Some(Log {
            file: Mutex::new(file),
            opened: Instant::now(),
        })
    })
    .as_ref()
}

pub(crate) struct Timer(Option<Instant>);

impl Timer {
    pub(crate) fn start() -> Self {
        Self(log().map(|_| Instant::now()))
    }

    pub(crate) fn engine(self, name: &str, files: usize) {
        self.write("engine", name, files, "");
    }

    pub(crate) fn tool(self, name: &str, command: &Command) {
        if self.0.is_some() {
            let last = command.get_args().filter(|arg| *arg != "--").last();
            let last = last.unwrap_or_default().to_string_lossy();
            self.write("tool", name, command.get_args().len(), &last);
        }
    }

    fn write(self, kind: &str, name: &str, args: usize, last: &str) {
        let Some((started, log)) = self.0.zip(log()) else {
            return;
        };
        let line = Line {
            kind,
            name,
            start_ms: started.saturating_duration_since(log.opened).as_millis(),
            ms: started.elapsed().as_millis(),
            args,
            last,
        };
        if let Ok(mut line) = serde_json::to_vec(&line) {
            line.push(b'\n');
            let mut file = log.file.lock().unwrap_or_else(PoisonError::into_inner);
            drop(file.write_all(&line));
            drop(file);
        }
    }
}
