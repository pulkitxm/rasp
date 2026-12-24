use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anyhow::{Result, anyhow};
use sqruff_lib::core::config::{FluffConfig, Value};
use sqruff_lib::core::linter::common::ParsedString;
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::linter::linted_file::LintedFile;
use sqruff_lib::core::rules::ErasedRule;
use sqruff_lib_core::dialects::Dialect;
use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::errors::{SQLBaseError, SQLParseError};
use sqruff_lib_core::parser::segments::Tables;

use super::config::{self, Settings};
use super::dialect::{self, Guess};
use super::engine::{self, Fixer};
use super::guard::{self, Allowed, Case, Difference};
use super::lexer::Syntax;
use super::rows;
use super::rules::{self, SeenCases, only_moves_text};
use super::shapes::Shapes;
use super::trail::Trail;
use super::withheld::{folds_names, never_changes_case};

pub(super) const UNPARSABLE: &str = "Unparsable section";
const TOO_LARGE: &str = "Maximum parse";
pub(super) const UNCLEAR_HASH: &str =
    "a `#` in it may start a comment or mean something else, so set the dialect";
pub(super) const BYTE_ORDER_MARK: char = '\u{feff}';

#[derive(Debug, Clone)]
pub(super) struct Unparsed {
    reason: String,
    line: Option<usize>,
    pub(super) too_large: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Piece<'a> {
    pub(super) text: &'a str,
    pub(super) last: bool,
    pub(super) ending: &'static str,
}

impl Unparsed {
    pub(super) const fn line(&self) -> Option<usize> {
        self.line
    }

    pub(super) const fn because(reason: String) -> Self {
        Self {
            reason,
            line: None,
            too_large: false,
        }
    }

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

pub(super) enum Rewritten {
    Text(String),
    Unparsed(Unparsed),
    Refused(Difference),
}

impl Rewritten {
    pub(super) const fn unparsed(&self) -> Option<&Unparsed> {
        match self {
            Self::Unparsed(unparsed) => Some(unparsed),
            _ => None,
        }
    }
}

pub(super) struct Setup {
    shapes: Shapes,
    layout: Independent,
    linter: Linter,
    rules: Vec<ErasedRule>,
    dialect: Dialect,
    no_grammar: Dialect,
    config: FluffConfig,
    case: Case,
}

#[derive(Debug, Clone, Copy)]
struct Independent {
    by_statement: bool,
    by_shape: bool,
    by_row: bool,
}

impl Independent {
    fn of(config: &FluffConfig) -> Self {
        let section = |path: [&str; 2]| {
            let section = config.raw.get(path[0])?.as_map()?;
            section.get(path[1])?.as_map()
        };
        let lines = |key: &str, default: i32| {
            section(["rules", "layout.newlines"])
                .and_then(|rule| rule.get(key))
                .and_then(Value::as_int)
                .unwrap_or(default)
        };
        let types = section(["layout", "type"]);
        let mut settings = types
            .into_iter()
            .flat_map(|types| types.values())
            .filter_map(Value::as_map)
            .flat_map(|settings| settings.values());
        let aligns = settings.any(|value| {
            value
                .as_string()
                .is_some_and(|value| value.starts_with("align"))
        });
        let commas = types
            .and_then(|types| types.get("comma")?.as_map()?.get("line_position"))
            .and_then(Value::as_string);
        Self {
            by_statement: lines("maximum_empty_lines_between_statements", 2) > 0
                && lines("maximum_empty_lines_between_batches", 1) > 0
                && lines("minimum_empty_lines_between_statements", 0) == 0,
            by_shape: !aligns,
            by_row: !aligns && commas.is_none_or(|commas| commas == "trailing"),
        }
    }
}

fn allowed_case(codes: &[&str], config: &FluffConfig) -> Case {
    let has = |code: &str| codes.contains(&code) && !never_changes_case(code, config);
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

type Plain = Arc<OnceLock<Option<Arc<Setup>>>>;

static PLAIN: Mutex<BTreeMap<DialectKind, Plain>> = Mutex::new(BTreeMap::new());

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
        let is_known =
            |other: &Known| other.used_for == used_for && other.settings == found.settings;
        if !known.iter().any(is_known) {
            known.push(found);
        }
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
            layout: Independent::of(&config),
            case: allowed_case(&codes, &config),
            rules: linter
                .rules()
                .map_err(|error| anyhow!("{}", error.value))?
                .to_vec(),
            dialect: engine::completed(
                config.get_dialect().clone(),
                config::has_at_parameters(&config),
            ),
            no_grammar: Dialect::new(),
            linter,
            config,
        })
    }

    fn fixer(&self, reads_again: bool) -> Fixer<'_> {
        Fixer {
            linter: &self.linter,
            dialect: &self.dialect,
            rules: &self.rules,
            no_grammar: &self.no_grammar,
            reads_again,
            passes: self
                .config
                .get("runaway_limit", "core")
                .as_int()
                .and_then(|limit| usize::try_from(limit).ok())
                .unwrap_or(1),
        }
    }

    fn placeholders(&self) -> bool {
        self.config.get("templater", "core").as_string() == Some("placeholder")
    }

    pub(super) fn syntax(&self) -> Syntax {
        Syntax::new(self.config.dialect_kind(), self.placeholders())
    }

    pub(super) fn formats_by_piece(&self, text: &str) -> bool {
        self.layout.by_statement
            && self.has_raw_text(text)
            && memchr::memmem::find(text.as_bytes(), b"noqa").is_none()
            && !config::has_inline(text)
            && !(self.syntax().is_ambiguous() && text.contains('\\'))
    }

    pub(super) fn needs_the_whole_file(&self, text: &str) -> bool {
        config::only_the_parser_chose(&self.config)
            || ((config::has_no_dialect(&self.config) || config::is_guess(&self.config))
                && text.contains('#'))
    }

    fn fix_and_look(&self, path: &Path, piece: Piece<'_>) -> Result<(Rewritten, SeenCases)> {
        let Piece { text, last, ending } = piece;
        let body = text.trim_end_matches(['\r', '\n']);
        let gap = text.get(body.len()..).unwrap_or("");
        let ended = !last && gap.len() > ending.len();
        let shown = if ended {
            [body, ending].concat()
        } else {
            text.to_owned()
        };
        let fixed = match self.fix_with(path, &shown, ending, |fixed| fixed)? {
            Rewritten::Text(mut text) if ended => {
                text.push_str(gap.get(ending.len()..).unwrap_or(""));
                Rewritten::Text(text)
            }
            other => other,
        };
        Ok((fixed, rules::take_seen()))
    }

    pub(super) fn fix_like_others(
        &self,
        path: &Path,
        piece: Piece<'_>,
    ) -> Result<(Rewritten, SeenCases)> {
        if !self.layout.by_shape || (piece.last && !ends_with_one_line_end(piece.text)) {
            return self.fix_and_look(path, piece);
        }
        let run = |text: &str| {
            let piece = Piece {
                text,
                last: false,
                ..piece
            };
            self.fix_and_look(path, piece)
        };
        let is_text = |text: &str| self.reads_as_one_text(text);
        let syntax = self.syntax();
        if self.layout.by_row {
            let limit = usize::try_from(self.shapes.limit()).unwrap_or(0);
            let one = |text: &str| {
                self.shapes.format(text, syntax, &is_text, |text| {
                    Ok(match run(text)? {
                        (Rewritten::Text(text), seen) => Some((text, seen)),
                        _ => None,
                    })
                })
            };
            if let Some((text, seen)) = rows::format(piece.text, syntax, limit, one)?
                && same_code(self, piece.text, &text).is_ok()
            {
                return Ok((Rewritten::Text(text), seen));
            }
        }
        let mut other = None;
        let found = self.shapes.format(piece.text, syntax, &is_text, |text| {
            Ok(match run(text)? {
                (Rewritten::Text(text), seen) => Some((text, seen)),
                found => {
                    other = Some(found);
                    None
                }
            })
        })?;
        match (found, other) {
            (_, Some(other)) => Ok(other),
            (Some((text, seen)), _) if same_code(self, piece.text, &text).is_ok() => {
                Ok((Rewritten::Text(text), seen))
            }
            _ => self.fix_and_look(path, piece),
        }
    }

    fn reads_as_one_text(&self, text: &str) -> bool {
        let inside = text.get(1..text.len().saturating_sub(1)).unwrap_or("");
        if memchr::memchr2(b'\\', b'\'', inside.as_bytes()).is_none() {
            return true;
        }
        engine::is_one_token(&self.dialect, text)
    }

    pub(super) fn unparsed(&self, violations: &[SQLBaseError]) -> Unparsed {
        let dialect = self.config.dialect_kind();
        let not_parsed = format!("could not be parsed as {} SQL", dialect.as_ref());
        let problem = violations.iter().find(|violation| violation.rule.is_none());
        match problem {
            None => Unparsed {
                reason: not_parsed,
                line: None,
                too_large: false,
            },
            Some(problem) if problem.description == UNPARSABLE => Unparsed {
                reason: not_parsed,
                line: Some(problem.line_no.max(1)),
                too_large: false,
            },
            Some(problem) => Unparsed {
                reason: format!(
                    "could not be parsed: {}",
                    problem.description.trim_end_matches('.')
                ),
                line: None,
                too_large: problem.description.starts_with(TOO_LARGE),
            },
        }
    }

    pub(super) fn plain(dialect: DialectKind) -> Option<Arc<Self>> {
        let plain = {
            let mut known = PLAIN.lock().unwrap_or_else(PoisonError::into_inner);
            Arc::clone(known.entry(dialect).or_default())
        };
        plain
            .get_or_init(|| {
                let settings = config::choose_dialect(Settings::new(), dialect);
                let config = FluffConfig::new(settings, None, None);
                Self::new(config, Use::Lint).ok().map(Arc::new)
            })
            .clone()
    }

    pub(super) fn reads(&self, path: &Path, statement: &str) -> bool {
        self.parse(&Tables::default(), path, statement)
            .is_ok_and(|parsed| parsed.tree.is_some() && parsed.violations.is_empty())
    }

    pub(super) fn lint(&self, path: &Path, source: &str) -> Result<LintedFile> {
        let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
        let tables = Tables::default();
        let parsed = self.parse(&tables, path, text)?;
        self.linter
            .lint_parsed(&tables, parsed, false)
            .map_err(|error| anyhow!("{}", error.value))
    }

    pub(super) fn parses(&self, path: &Path, statement: &str) -> bool {
        self.parsed(&Tables::default(), path, statement)
            .is_ok_and(|parsed| parsed.tree.is_some() && parsed.violations.is_empty())
    }

    fn parsed(&self, tables: &Tables, path: &Path, text: &str) -> Result<ParsedString> {
        let name = path.to_string_lossy().into_owned();
        let rendered = self
            .linter
            .render_string(text, name.clone(), &self.config)
            .map_err(|error| anyhow!("{}", error.value))?;
        rules::forget_the_last_file();
        Ok(engine::parse(
            &self.linter,
            &self.dialect,
            tables,
            name,
            rendered,
        ))
    }

    fn parse(&self, tables: &Tables, path: &Path, text: &str) -> Result<ParsedString> {
        let mut parsed = self.parsed(tables, path, text)?;
        let problem = parsed.tree.as_ref().and_then(|tree| {
            if config::has_no_dialect(&self.config) {
                let has_no_comments = config::has_no_comments_with_a_hash(&self.config);
                dialect::hides_an_operator(tree, has_no_comments).then_some(UNCLEAR_HASH)
            } else if config::is_guess(&self.config) {
                let guess = Guess {
                    dialect: self.config.dialect_kind(),
                    only_the_parser_chose: config::only_the_parser_chose(&self.config),
                    shown: config::shown(&self.config),
                };
                dialect::misread(guess, tree)
            } else {
                None
            }
        });
        if let Some(misread) = problem {
            let error = SQLParseError {
                description: misread.to_owned(),
                segment: None,
            };
            parsed.violations.push(error.into());
        }
        Ok(parsed)
    }

    fn has_raw_text(&self, text: &str) -> bool {
        let core = |key: &str| self.config.get(key, "core").as_string();
        let count = |byte: u8| memchr::memchr_iter(byte, text.as_bytes()).count();
        let endings = count(b'\r');
        let pairs = memchr::memmem::find_iter(text.as_bytes(), b"\r\n").count();
        core("templater").is_none_or(|name| name == "raw")
            && (endings == 0 || (endings == pairs && count(b'\n') == pairs))
    }

    pub(super) fn fix(&self, path: &Path, source: &str) -> Result<Rewritten> {
        self.fix_with(path, source, line_ending(source), |fixed| fixed)
    }

    fn fix_with(
        &self,
        path: &Path,
        source: &str,
        ending: &'static str,
        change: impl FnOnce(String) -> String,
    ) -> Result<Rewritten> {
        let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
        let mark = source.get(..source.len() - text.len()).unwrap_or("");
        let tables = Tables::default();
        let parsed = self.parse(&tables, path, text)?;
        let Some(tree) = parsed.tree.filter(|_| parsed.violations.is_empty()) else {
            return Ok(Rewritten::Unparsed(self.unparsed(&parsed.violations)));
        };
        let file = parsed.templated_file;
        let is_raw = self.has_raw_text(text);
        let dialect = self.config.get_dialect();
        let mut trail = Trail::new(
            text,
            dialect,
            self.case,
            !folds_names(&self.config),
            self.placeholders(),
        );
        let tree = self.fixer(is_raw).fix(&tables, tree, &file, &mut trail)?;
        let fixed = if is_raw {
            tree.raw().replace('\n', ending)
        } else {
            let patches = tree.iter_patches(&file);
            let map = parsed.newline_map;
            let file =
                LintedFile::new(parsed.filename, patches, file, map, Vec::new(), false, None);
            patched(text, &file)
        };
        let fixed = change(fixed);
        if fixed == text {
            return Ok(Rewritten::Text(source.to_owned()));
        }
        let checked = trail.finish(&fixed).and_then(|()| {
            if config::may_be_postgres(&self.config) && text.contains('#') {
                return guard::keeps_order(text, &fixed);
            }
            Ok(())
        });
        Ok(match checked {
            Ok(()) => Rewritten::Text([mark, &fixed].concat()),
            Err(difference) => Rewritten::Refused(difference),
        })
    }
}

fn patched(text: &str, file: &LintedFile) -> String {
    let ending = line_ending(text);
    let mut fixed = String::with_capacity(text.len());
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
    fixed
}

fn ends_with_one_line_end(text: &str) -> bool {
    text.strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .is_some_and(|rest| !rest.is_empty() && !rest.ends_with(['\n', '\r']))
}

pub(super) fn line_ending(text: &str) -> &'static str {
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
            counts_case: !folds_names(&setup.config),
            case: Case::Keywords,
            placeholders: setup.placeholders(),
            keywords: None,
        },
    )
}

#[cfg(test)]
mod tests;
