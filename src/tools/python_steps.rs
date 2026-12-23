use std::path::Path;
use std::sync::LazyLock;

use rasp_ci::shell::{PythonIssue, PythonScript};
use ruff_linter::RuleSelector;
use ruff_linter::linter::{ParseSource, lint_only};
use ruff_linter::registry::Linter as Origin;
use ruff_linter::settings::LinterSettings;
use ruff_linter::settings::flags::Noqa;
use ruff_linter::source_kind::SourceKind;
use ruff_python_ast::PySourceType;
use ruff_python_ast::token::TokenKind;
use ruff_python_parser::{ParseOptions, parse_unchecked};
use ruff_text_size::Ranged as _;

use crate::diagnostic::LineIndex;
use crate::fmt::depth;

static SETTINGS: LazyLock<LinterSettings> = LazyLock::new(|| LinterSettings {
    rules: RuleSelector::Linter(Origin::Pyflakes).all_rules().collect(),
    ..LinterSettings::default()
});

const STACK: usize = 64 << 20;
const STACK_PER_BYTE: usize = 8 << 10;
const MAX_LENGTH: usize = 64 << 10;
const NAMES: [&str; 6] = ["F401", "F811", "F821", "F822", "F823", "F841"];

const fn opens_a_block(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::If
            | TokenKind::Elif
            | TokenKind::Else
            | TokenKind::For
            | TokenKind::While
            | TokenKind::With
            | TokenKind::Try
            | TokenKind::Except
            | TokenKind::Finally
            | TokenKind::Class
            | TokenKind::Def
            | TokenKind::Async
            | TokenKind::Match
            | TokenKind::Case
    )
}

fn hides_names(script: &PythonScript) -> bool {
    if script.masks.is_empty() {
        return false;
    }
    let parsed = parse_unchecked(&script.text, ParseOptions::from(PySourceType::Python));
    let mut starts = true;
    let mut brackets = 0_usize;
    let mut opens_block = false;
    let mut lambdas = 0_usize;
    let mut tokens = parsed
        .tokens()
        .iter()
        .filter(|token| {
            !matches!(
                token.kind(),
                TokenKind::Comment | TokenKind::NonLogicalNewline
            )
        })
        .peekable();
    while let Some(token) = tokens.next() {
        if starts {
            opens_block = opens_a_block(token.kind());
            lambdas = 0;
        }
        match token.kind() {
            TokenKind::Lambda if brackets == 0 => lambdas += 1,
            TokenKind::Lpar | TokenKind::Lsqb | TokenKind::Lbrace => brackets += 1,
            TokenKind::Rpar | TokenKind::Rsqb | TokenKind::Rbrace => {
                brackets = brackets.saturating_sub(1);
            }
            TokenKind::Identifier => {
                let range = token.range();
                let name = script
                    .text
                    .get(range.start().to_usize()..range.end().to_usize())
                    .unwrap_or_default();
                let mask = script
                    .masks
                    .iter()
                    .find(|mask| name.contains(mask.as_str()));
                let ends = tokens.peek().is_none_or(|next| {
                    matches!(
                        next.kind(),
                        TokenKind::Newline | TokenKind::Semi | TokenKind::EndOfFile
                    )
                });
                if mask.is_some_and(|mask| mask != name || (starts && ends && brackets == 0)) {
                    return true;
                }
            }
            _ => {}
        }
        let ends_header = token.kind() == TokenKind::Colon && brackets == 0;
        starts = ends_header && lambdas == 0 && opens_block
            || matches!(
                token.kind(),
                TokenKind::Newline | TokenKind::Indent | TokenKind::Dedent | TokenKind::Semi
            );
        if ends_header {
            lambdas = lambdas.saturating_sub(1);
        }
    }
    false
}

fn issues(script: &PythonScript) -> Vec<PythonIssue> {
    let source = SourceKind::Python {
        code: script.text.to_string(),
        is_stub: false,
    };
    let result = lint_only(
        Path::new("step.py"),
        None,
        &SETTINGS,
        Noqa::Enabled,
        &source,
        PySourceType::Python,
        ParseSource::None,
    );
    let index = LineIndex::new(&script.text);
    let hides_names = hides_names(script);
    let is_masked = |text: &str| script.masks.iter().any(|mask| text.contains(mask.as_str()));
    result
        .diagnostics
        .iter()
        .filter(|found| script.masks.is_empty() || !found.is_invalid_syntax())
        .filter(|found| !hides_names || !NAMES.contains(&found.secondary_code_or_id()))
        .filter_map(|found| {
            let range = found.range()?;
            let start = range.start().to_usize();
            let text = script.text.get(start..range.end().to_usize());
            if text.is_some_and(is_masked) || is_masked(found.headline_message()) {
                return None;
            }
            let (line, column) = index.position(&script.text, start);
            Some(PythonIssue {
                code: found.secondary_code_or_id().to_owned(),
                line,
                column,
                message: found.headline_message().to_owned(),
            })
        })
        .collect()
}

fn check_one(script: &PythonScript) -> Result<Vec<PythonIssue>, String> {
    if script.text.len() > MAX_LENGTH {
        return Err("it is too large".to_owned());
    }
    if depth::nesting(&script.text, depth::Syntax::Python) > depth::MAX_NESTING {
        return Err("it is nested too deeply".to_owned());
    }
    Ok(issues(script))
}

pub(super) fn check(scripts: &[&PythonScript]) -> Vec<Result<Vec<PythonIssue>, String>> {
    let lengths = scripts.iter().map(|script| script.text.len());
    let Some(longest) = lengths.max() else {
        return Vec::new();
    };
    let work = || scripts.iter().map(|script| check_one(script)).collect();
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK + STACK_PER_BYTE * longest.min(MAX_LENGTH))
            .spawn_scoped(scope, work)
            .map_err(|error| error.to_string())
            .and_then(|thread| thread.join().map_err(|_| "the check panicked".to_owned()))
            .unwrap_or_else(|reason| vec![Err(reason); scripts.len()])
    })
}
