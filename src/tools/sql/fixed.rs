use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Result, anyhow};
use sqruff_lib::core::config::{FluffConfig, Value};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::linter::linted_file::LintedFile;
use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::errors::SQLBaseError;
use sqruff_lib_core::parser::segments::Tables;

use super::config::{self, Settings};
use super::guard::{self, Allowed, Case, Changes, Difference};
use super::lexer::Syntax;
use super::rows;
use super::rules::{self, SeenCases};
use super::shapes::Shapes;
use super::withheld::never_changes_case;

pub(super) const UNPARSABLE: &str = "Unparsable section";
const BYTE_ORDER_MARK: char = '\u{feff}';

#[derive(Debug)]
pub(super) struct Unparsed {
    reason: String,
    line: Option<usize>,
}

impl Unparsed {
    pub(super) fn later(mut self, lines: usize) -> Self {
        self.line = self.line.map(|line| line + lines);
        self
    }
}

impl std::fmt::Display for Unparsed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason)?;
        self.line
            .map_or(Ok(()), |line| write!(f, " at line {line}"))
    }
}

pub(super) enum Fixed {
    Text(String),
    Unparsed(Unparsed),
    Refused(Difference),
}

enum Outcome {
    Linted(LintedFile, Changes),
    Unparsed(Unparsed),
}

pub(super) struct Setup {
    shapes: Shapes,
    linter: Linter,
    config: FluffConfig,
    case: Case,
    comments_leave_statements: bool,
}

fn only_moves_text(code: &str) -> bool {
    code.starts_with("LT") || matches!(code, "CP01" | "CP04" | "JJ01")
}

fn allowed_case(codes: &[&str], dialect: DialectKind) -> Case {
    let has = |code: &str| codes.contains(&code) && !never_changes_case(code, dialect);
    if has("CP02") {
        Case::Any
    } else if has("CP03") || has("CP05") {
        Case::Calls
    } else {
        Case::Keywords
    }
}

fn with_rules(config: &FluffConfig) -> Result<Linter> {
    let linter = Linter::new(config.clone(), None, None, true).map_err(|e| anyhow!(e))?;
    linter
        .set_ruleset(&rules::RULES)
        .map_err(|error| anyhow!("{}", error.value))?;
    Ok(linter)
}

fn codes(linter: &Linter) -> Result<Vec<&'static str>> {
    Ok(linter
        .rules()
        .map_err(|error| anyhow!("{}", error.value))?
        .iter()
        .map(|rule| rule.code())
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Use {
    Format,
    Fix,
    Lint,
}

struct Known {
    settings: Settings,
    used_for: Use,
    setup: Arc<Setup>,
}

static KNOWN: Mutex<Vec<Known>> = Mutex::new(Vec::new());
const MOST_KNOWN: usize = 64;

impl Setup {
    pub(super) fn of(settings: Settings, text: &str, used_for: Use) -> Result<Arc<Self>> {
        if config::has_inline(text) {
            return Self::new(config::with_inline(settings, text)?, used_for).map(Arc::new);
        }
        if let Some(setup) = Self::known(&settings, used_for) {
            return Ok(setup);
        }
        let config = FluffConfig::new(settings.clone(), None, None);
        let setup = Arc::new(Self::new(config, used_for)?);
        let found = Known {
            settings,
            used_for,
            setup: Arc::clone(&setup),
        };
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if known.len() >= MOST_KNOWN {
            known.clear();
        }
        known.push(found);
        drop(known);
        Ok(setup)
    }

    fn known(settings: &Settings, used_for: Use) -> Option<Arc<Self>> {
        KNOWN
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|known| known.used_for == used_for && known.settings == *settings)
            .map(|known| Arc::clone(&known.setup))
    }

    fn new(mut config: FluffConfig, used_for: Use) -> Result<Self> {
        let mut linter = with_rules(&config)?;
        let mut codes = codes(&linter)?;
        if used_for == Use::Format {
            codes.retain(|code| only_moves_text(code));
            let allowed = codes
                .iter()
                .map(|code| Value::String((*code).into()))
                .collect();
            config.set_core_override("rule_allowlist", Value::Array(allowed));
            linter = with_rules(&config)?;
        }
        Ok(Self {
            shapes: Shapes::new(
                config
                    .get("max_line_length", "core")
                    .as_int()
                    .and_then(|limit| u32::try_from(limit).ok())
                    .unwrap_or(0),
            ),
            case: allowed_case(&codes, config.dialect_kind()),
            comments_leave_statements: codes.contains(&"CV06"),
            linter,
            config,
        })
    }

    fn placeholders(&self) -> bool {
        self.config.get("templater", "core").as_string() == Some("placeholder")
    }

    pub(super) fn syntax(&self) -> Syntax {
        Syntax::new(self.config.dialect_kind(), self.placeholders())
    }

    pub(super) fn formats_by_piece(&self, text: &str) -> bool {
        let core = |key: &str| self.config.get(key, "core").as_string();
        let endings = memchr::memchr_iter(b'\r', text.as_bytes()).count();
        let lines = memchr::memchr_iter(b'\n', text.as_bytes()).count();
        core("templater").is_none_or(|name| name == "raw")
            && memchr::memmem::find(text.as_bytes(), b"noqa").is_none()
            && !config::has_inline(text)
            && !(self.syntax().is_ambiguous() && text.contains('\\'))
            && (endings == 0 || (endings == lines && line_ending(text) == "\r\n"))
    }

    pub(super) fn fix_and_look(
        &self,
        path: &Path,
        piece: &str,
        last: bool,
    ) -> Result<(Fixed, SeenCases)> {
        drop(rules::take_seen());
        let body = piece.trim_end_matches(['\r', '\n']);
        let gap = piece.get(body.len()..).unwrap_or("");
        let ending = if gap.starts_with('\r') { "\r\n" } else { "\n" };
        let ended = !last && gap.len() > ending.len();
        let shown = if ended {
            [body, ending].concat()
        } else {
            piece.to_owned()
        };
        let fixed = match self.fix(path, &shown)? {
            Fixed::Text(mut text) if ended => {
                text.push_str(gap.get(ending.len()..).unwrap_or(""));
                Fixed::Text(text)
            }
            other => other,
        };
        Ok((fixed, rules::take_seen()))
    }

    pub(super) fn fix_like_others(
        &self,
        path: &Path,
        piece: &str,
        last: bool,
    ) -> Result<(Fixed, SeenCases)> {
        let whole = |piece: &str| {
            self.shapes.format(piece, self.syntax(), |piece| {
                Ok(match self.fix_and_look(path, piece, false)? {
                    (Fixed::Text(text), mut seen) => {
                        let passes = std::mem::take(&mut seen.passes);
                        Some((text, seen, passes))
                    }
                    _ => None,
                })
            })
        };
        if !last || ends_with_one_line_end(piece) {
            let limit = usize::try_from(self.shapes.limit()).unwrap_or(0);
            let mut found = rows::format(piece, self.syntax(), limit, whole)?;
            if found.is_none() {
                found = whole(piece)?;
            }
            if let Some((text, seen)) = found
                && same_code(self, piece, &text).is_ok()
            {
                return Ok((Fixed::Text(text), seen));
            }
        }
        self.fix_and_look(path, piece, last)
    }

    pub(super) fn unparsed(&self, violations: &[SQLBaseError]) -> Unparsed {
        let dialect = self.config.dialect_kind();
        let not_parsed = format!("could not be parsed as {} SQL", dialect.as_ref());
        let problem = violations.iter().find(|violation| violation.rule.is_none());
        match problem {
            None => Unparsed {
                reason: not_parsed,
                line: None,
            },
            Some(problem) if problem.description == UNPARSABLE => Unparsed {
                reason: not_parsed,
                line: Some(problem.line_no.max(1)),
            },
            Some(problem) => Unparsed {
                reason: format!(
                    "could not be parsed: {}",
                    problem.description.trim_end_matches('.')
                ),
                line: None,
            },
        }
    }

    pub(super) fn lint(&self, path: &Path, source: &str) -> Result<LintedFile> {
        let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
        match self.run(path, text, false)? {
            Outcome::Linted(file, _) => Ok(file),
            Outcome::Unparsed(unparsed) => Err(anyhow!("it {unparsed}")),
        }
    }

    fn run(&self, path: &Path, text: &str, fix: bool) -> Result<Outcome> {
        let rendered = self
            .linter
            .render_string(text, path.to_string_lossy().into_owned(), &self.config)
            .map_err(|error| anyhow!("{}", error.value))?;
        let tables = Tables::default();
        let parsed = self.linter.parse_rendered(&tables, rendered);
        if fix && parsed.tree.is_some() && !parsed.violations.is_empty() {
            return Ok(Outcome::Unparsed(self.unparsed(&parsed.violations)));
        }
        rules::start_recording(only_moves_text);
        let linted = self
            .linter
            .lint_parsed(&tables, parsed, fix)
            .map_err(|error| anyhow!("{}", error.value));
        let changes = rules::take_recorded();
        Ok(Outcome::Linted(linted?, changes))
    }

    pub(super) fn fix(&self, path: &Path, source: &str) -> Result<Fixed> {
        let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
        let (file, changes) = match self.run(path, text, true)? {
            Outcome::Linted(file, changes) => (file, changes),
            Outcome::Unparsed(unparsed) => return Ok(Fixed::Unparsed(unparsed)),
        };
        if file.has_parse_or_templating_errors() {
            return Ok(Fixed::Unparsed(self.unparsed(file.violations())));
        }
        let ending = line_ending(text);
        let mut fixed = String::with_capacity(source.len());
        fixed.push_str(source.get(..source.len() - text.len()).unwrap_or(""));
        let mut at = 0;
        for patch in file.source_patches() {
            fixed.push_str(text.get(at..patch.source_slice.start).unwrap_or(""));
            if ending == "\n" {
                fixed.push_str(&patch.fixed_raw);
            } else {
                let unix = patch.fixed_raw.replace("\r\n", "\n");
                fixed.push_str(&unix.replace('\n', ending));
            }
            at = patch.source_slice.end;
        }
        fixed.push_str(text.get(at..).unwrap_or(""));
        if fixed == source {
            return Ok(Fixed::Text(fixed));
        }
        let allowed = Allowed {
            dialect: self.config.get_dialect(),
            case: self.case,
            comments_leave_statements: self.comments_leave_statements,
            placeholders: self.placeholders(),
            changes,
        };
        Ok(match guard::compare(source, &fixed, &allowed) {
            Ok(()) => Fixed::Text(fixed),
            Err(difference) => Fixed::Refused(difference),
        })
    }
}

fn ends_with_one_line_end(text: &str) -> bool {
    text.strip_suffix('\n')
        .is_some_and(|rest| !rest.is_empty() && !rest.ends_with(['\n', '\r']))
}

fn line_ending(text: &str) -> &'static str {
    let lines = memchr::memchr_iter(b'\n', text.as_bytes()).count();
    let pairs = memchr::memmem::find_iter(text.as_bytes(), b"\r\n").count();
    if pairs * 2 > lines { "\r\n" } else { "\n" }
}

pub(super) fn same_code(setup: &Setup, before: &str, after: &str) -> Result<(), Difference> {
    guard::compare(
        before,
        after,
        &Allowed {
            dialect: setup.config.get_dialect(),
            case: Case::Keywords,
            comments_leave_statements: false,
            placeholders: setup.placeholders(),
            changes: Changes::default(),
        },
    )
}
