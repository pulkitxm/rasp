use std::io::Read as _;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};

use super::graph::Node;
use crate::child::Session;
use crate::deploy::check;

const LONGEST_START: Duration = Duration::from_secs(120);
const ASK_EVERY: Duration = Duration::from_millis(150);
const KEPT: usize = 64 * 1024;
const SHOWN: usize = 20;

type Log = Arc<Mutex<Vec<u8>>>;

struct Server {
    id: String,
    session: Option<Session>,
    log: Log,
}

impl Server {
    fn end(&mut self) {
        if let Some(session) = self.session.take() {
            _ = session.end();
        }
    }

    fn text(&self) -> String {
        let log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&log).into_owned()
    }

    fn ended(&mut self) -> Option<String> {
        let status = self.session.as_mut()?.try_wait().ok()??;
        Some(
            status
                .code()
                .map_or_else(|| "a signal".to_owned(), |code| format!("exit {code}")),
        )
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.end();
    }
}

#[derive(Default)]
pub(crate) struct Servers(Mutex<Vec<Server>>);

fn with_reason(mut log: String, reason: &str) -> String {
    if !log.is_empty() && !log.ends_with('\n') {
        log.push('\n');
    }
    log.push_str("rasp: ");
    log.push_str(reason);
    log.push('\n');
    log
}

impl Servers {
    pub(super) fn start(
        &self,
        node: &Node,
        command: Command,
        address: &str,
    ) -> Result<(Option<i32>, String)> {
        if check::answers(address) {
            bail!(
                "something answers at {address} already, so the checks would look at that and not at this task; stop it first"
            );
        }
        let own = crate::child::in_own_session(&command);
        let is_own = own.is_some() || cfg!(windows);
        let mut command = own.unwrap_or(command);
        let (mut reader, writer) = std::io::pipe().context("cannot create a pipe")?;
        _ = command
            .stdin(Stdio::null())
            .stdout(writer.try_clone()?)
            .stderr(writer);
        let log = Log::default();
        let kept = Arc::clone(&log);
        let listen = move || {
            let mut buffer = vec![0; 16 * 1024];
            while let Ok(read @ 1..) = reader.read(&mut buffer) {
                let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
                kept.extend(buffer.iter().take(read));
                let old = kept.len().saturating_sub(KEPT);
                if old > 0 {
                    let rest = kept.iter().skip(old);
                    let line = rest.take_while(|byte| **byte != b'\n').count();
                    let whole = old + line + 1;
                    let old = if whole < kept.len() { whole } else { old };
                    drop(kept.drain(..old));
                }
            }
        };
        let thread = std::thread::Builder::new().spawn(listen);
        drop(thread.context("cannot start a thread that reads what the task prints")?);
        let session = Session::start(&mut command, is_own).context("cannot start the task")?;
        drop(command);
        let mut server = Server {
            id: node.id.clone(),
            session: Some(session),
            log,
        };
        let started = Instant::now();
        loop {
            if let Some(code) = server.ended() {
                std::thread::sleep(ASK_EVERY);
                let reason = format!("it ended with {code} before {address} answered");
                return Ok((Some(1), with_reason(server.text(), &reason)));
            }
            if check::answers(address) {
                break;
            }
            if started.elapsed() > LONGEST_START {
                let reason = format!(
                    "{address} did not answer within {} seconds",
                    LONGEST_START.as_secs()
                );
                return Ok((Some(1), with_reason(server.text(), &reason)));
            }
            std::thread::sleep(ASK_EVERY);
        }
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(server);
        Ok((Some(0), format!("answers at {address}\n")))
    }

    pub(super) fn end(&self, has_failed: bool) -> Vec<String> {
        let mut servers =
            std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        let mut said = Vec::new();
        for server in &mut servers {
            let ended = server.ended();
            server.end();
            if let Some(code) = ended {
                said.push(format!(
                    "! the server {} ended with {code} before the run was over",
                    server.id
                ));
            }
            let text = server.text();
            if has_failed && !text.trim().is_empty() {
                said.push(format!("last lines of the server {}", server.id));
                let lines: Vec<&str> = text.trim_end().lines().collect();
                let from = lines.len().saturating_sub(SHOWN);
                said.extend(lines.iter().skip(from).map(|line| format!("  {line}")));
            }
        }
        said
    }
}
