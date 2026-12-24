use lsp_server::ErrorCode;
use lsp_types::TextEdit;

use super::analysis;
use super::pool::Ended;
use super::text::{Encoding, Text};

const REFUSED: i32 = -32803;

#[derive(Debug)]
pub(super) struct Refusal {
    pub(super) code: i32,
    pub(super) message: String,
}

impl Refusal {
    pub(super) fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code: code as i32,
            message: message.into(),
        }
    }

    pub(super) fn changed() -> Self {
        Self::new(
            ErrorCode::ContentModified,
            "the file changed in the meantime",
        )
    }

    fn failed(message: impl Into<String>) -> Self {
        Self {
            code: REFUSED,
            message: message.into(),
        }
    }

    fn unfixed(reason: &str) -> Self {
        Self::failed(format!("rasp could not fix this file: {reason}"))
    }
}

#[derive(Debug, Default)]
pub(super) struct Reply {
    pub(super) edits: Vec<TextEdit>,
    pub(super) notes: Vec<String>,
}

pub(super) fn formatted(ended: Ended, text: &Text, encoding: Encoding) -> Result<Reply, Refusal> {
    let output = match ended {
        Ended::Finished(output) => output,
        Ended::Cancelled => return Err(Refusal::changed()),
        Ended::TimedOut => return Err(Refusal::failed("formatting took too long")),
        Ended::Failed(reason) => return Err(Refusal::failed(reason)),
    };
    if output.code != Some(0) {
        let reason = output.stderr.trim();
        return Err(Refusal::failed(if reason.is_empty() {
            "rasp fmt left this file alone"
        } else {
            reason
        }));
    }
    let updated = String::from_utf8(output.stdout)
        .map_err(|_| Refusal::failed("the formatted text is not valid UTF-8"))?;
    if updated.trim().is_empty() && !text.body().trim().is_empty() {
        return Err(Refusal::failed("the formatter printed nothing"));
    }
    let notes = output
        .stderr
        .lines()
        .filter_map(|line| line.strip_prefix("warning: "))
        .filter(|line| line.contains("left unformatted") || line.contains("left as it was"))
        .map(str::to_owned)
        .collect();
    Ok(Reply {
        edits: text.edits_to(&updated, encoding),
        notes,
    })
}

pub(super) fn fixed(ended: &Ended, text: &Text, encoding: Encoding) -> Result<Reply, Refusal> {
    let Ended::Finished(output) = ended else {
        return Err(Refusal::unfixed("the run did not finish"));
    };
    let Some((_, trailer)) = analysis::trailer(output) else {
        return Err(Refusal::unfixed(output.stderr.trim()));
    };
    if let Some(reason) = trailer.refused {
        return Err(Refusal::unfixed(if reason.is_empty() {
            output.stderr.trim()
        } else {
            &reason
        }));
    }
    let updated = trailer
        .text
        .ok_or_else(|| Refusal::unfixed("it is not a file rasp checks"))?;
    Ok(Reply {
        edits: text.edits_to(&updated, encoding),
        notes: Vec::new(),
    })
}
