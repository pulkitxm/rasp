use std::io::{BufRead as _, BufReader, Read as _};
use std::process::{ChildStderr, ChildStdout, Command};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail};
use serde_json::Value;

use super::environment;
use super::lighthouse::Refused;
use super::runtime::{Engine, Runtime};
use crate::child::Companion;

pub(crate) const SCRIPT: &str = include_str!("worker.mjs");
const RESULTS_PER_CHROME: usize = 200;
const LAST_WORDS: usize = 16 * 1024;
const WARM_UP: Duration = Duration::from_mins(1);
const TO_SAY_WHY: Duration = Duration::from_secs(10);

pub(crate) struct Worker {
    process: Companion,
    replies: Receiver<Vec<u8>>,
    last_words: Option<JoinHandle<Vec<u8>>>,
    results: usize,
    is_cold: bool,
    says_why: bool,
}

fn listen(stdout: ChildStdout) -> std::io::Result<Receiver<Vec<u8>>> {
    let (send, replies) = sync_channel(1);
    let work = move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut line = Vec::new();
            match reader.read_until(b'\n', &mut line) {
                Ok(read) if read > 0 && line.ends_with(b"\n") => {
                    if send.send(line).is_err() {
                        break;
                    }
                }
                _ => break,
            }
        }
    };
    drop(std::thread::Builder::new().spawn(work)?);
    Ok(replies)
}

fn overhear(mut stderr: ChildStderr) -> std::io::Result<JoinHandle<Vec<u8>>> {
    std::thread::Builder::new().spawn(move || {
        let mut kept = Vec::new();
        let mut part = [0_u8; 4096];
        while let Ok(read @ 1..) = stderr.read(&mut part) {
            kept.extend_from_slice(part.get(..read).unwrap_or_default());
            let extra = kept.len().saturating_sub(LAST_WORDS);
            drop(kept.drain(..extra));
        }
        kept
    })
}

fn last_lines(text: &str) -> String {
    let lines: Vec<&str> = text.trim().lines().collect();
    lines
        .get(lines.len().saturating_sub(15)..)
        .unwrap_or_default()
        .join("\n")
}

impl Worker {
    pub(crate) fn start(runtime: &Runtime) -> Result<Self> {
        let mut process = Companion::start(|scratch| {
            let mut command = match &runtime.engine {
                Engine::Managed { home, node } => {
                    let mut command = Command::new(node);
                    _ = command
                        .args(["--input-type=module", "--eval", SCRIPT, "--"])
                        .arg(home);
                    command
                }
                Engine::Program(program) => {
                    crate::child::private_folder(scratch)?;
                    Command::new(program)
                }
            };
            _ = command.arg(&runtime.chrome).arg(scratch);
            if cfg!(windows) && matches!(runtime.engine, Engine::Managed { .. }) {
                _ = command.arg(std::env::current_exe()?);
            }
            environment::clean(&mut command);
            for variable in ["TMPDIR", "TEMP", "TMP"] {
                _ = command.env(variable, scratch);
            }
            Ok(command)
        })
        .with_context(|| format!("cannot start Lighthouse ({})", runtime.lighthouse_label))?;
        let (stdout, stderr) = process
            .pipes()
            .ok_or_else(|| anyhow!("Lighthouse started without its pipes"))?;
        let heard = listen(stdout).and_then(|replies| Ok((replies, overhear(stderr)?)));
        let (replies, last_words) = match heard {
            Ok(heard) => heard,
            Err(error) => {
                process.end();
                return Err(error).context("cannot start a thread that listens to Lighthouse");
            }
        };
        Ok(Self {
            process,
            replies,
            last_words: Some(last_words),
            results: 0,
            is_cold: matches!(runtime.engine, Engine::Managed { .. }),
            says_why: matches!(runtime.engine, Engine::Managed { .. }),
        })
    }

    pub(crate) const fn worn_out(&self) -> bool {
        self.results >= RESULTS_PER_CHROME
    }

    fn died(&mut self) -> String {
        self.process.end();
        let said = self
            .last_words
            .take()
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default();
        last_lines(&String::from_utf8_lossy(&said))
    }

    pub(crate) fn ask(&mut self, request: &Value, limit: Duration) -> Result<Value> {
        if self.is_cold {
            drop(self.exchange(
                &serde_json::json!({ "warmUp": true }),
                WARM_UP,
                Duration::ZERO,
            )?);
            self.is_cold = false;
        }
        let more = if self.says_why {
            TO_SAY_WHY
        } else {
            Duration::ZERO
        };
        self.results += 1;
        self.exchange(request, limit, more)
    }

    fn exchange(&mut self, request: &Value, limit: Duration, more: Duration) -> Result<Value> {
        let sent = self.process.ask(format!("{request}\n").as_bytes());
        let reply = match sent {
            Ok(()) => self.replies.recv_timeout(limit.saturating_add(more)),
            Err(_) => Err(RecvTimeoutError::Disconnected),
        };
        let line = match reply {
            Ok(line) => line,
            Err(RecvTimeoutError::Timeout) => {
                self.process.end();
                bail!(
                    "Lighthouse did not finish: it timed out after {}s",
                    limit.as_secs()
                );
            }
            Err(RecvTimeoutError::Disconnected) => bail!("Lighthouse stopped:\n{}", self.died()),
        };
        let mut reply: Value =
            serde_json::from_slice(&line).context("Lighthouse printed no JSON report")?;
        if let Some(error) = reply.get("error").and_then(Value::as_str) {
            bail!("Lighthouse failed: {error}");
        }
        if let Some(reason) = reply.get("unfinished").and_then(Value::as_str) {
            let text = format!("Lighthouse did not finish: {reason}");
            if reply.get("final").and_then(Value::as_bool) != Some(true) {
                bail!(text);
            }
            self.results = RESULTS_PER_CHROME;
            return Err(Refused(text).into());
        }
        reply
            .get_mut("report")
            .map(Value::take)
            .ok_or_else(|| anyhow!("Lighthouse printed no report"))
    }
}
