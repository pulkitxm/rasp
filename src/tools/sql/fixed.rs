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
use sqruff_lib_core::errors::SQLBaseError;
use sqruff_lib_core::parser::segments::Tables;

use super::config::{self, Settings};
use super::cover::{self, Covers, Unread};
use super::engine::{self, Fixer};
use super::guard::{self, Allowed, Case, Difference};
use super::lexer::Syntax;
use super::rows;
use super::rules::{self, SeenCases, only_moves_text};
use super::shapes::Shapes;
use super::trail::Trail;
use super::withheld::never_changes_case;

pub(super) const UNPARSABLE: &str = "Unparsable section";
const TOO_LARGE: &str = "Maximum parse";
pub(super) const BYTE_ORDER_MARK: char = '\u{feff}';

#[derive(Debug)]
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
    pub(super) const fn has_line(&self) -> bool {
        self.line.is_some()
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

pub(super) struct Checked {
    file: LintedFile,
    covers: Option<Covers>,
    source: String,
    pub(super) unread: Vec<Unread>,
}

impl Checked {
    pub(super) fn has_errors(&self) -> bool {
        self.file.has_parse_or_templating_errors()
    }

    pub(super) fn all(&self) -> &[SQLBaseError] {
        self.file.violations()
    }

    pub(super) fn violations(&self) -> impl Iterator<Item = &SQLBaseError> {
        self.all().iter().filter(|violation| {
            let Some(covers) = &self.covers else {
                return true;
            };
            violation
                .rule
                .as_ref()
                .is_none_or(|rule| covers.judges(rule.code, &violation.source_slice, &self.source))
        })
    }

    pub(super) fn message(&self, violation: &SQLBaseError) -> String {
        self.covers.as_ref().map_or_else(
            || violation.description.clone(),
            |covers| {
                covers.in_words_of_the_file(
                    &violation.description,
                    &violation.source_slice,
                    &self.source,
                )
            },
        )
    }
}

pub(super) enum Rewritten {
    Text(String),
    Unparsed(Unparsed),
    Refused(Difference),
}

pub(super) struct Setup {
    shapes: Shapes,
    layout: Independent,
    linter: Linter,
    covered: OnceLock<Linter>,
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
            layout: Independent::of(&config),
            case: allowed_case(&codes, config.dialect_kind()),
            rules: linter
                .rules()
                .map_err(|error| anyhow!("{}", error.value))?
                .to_vec(),
            dialect: engine::completed(config.get_dialect().clone()),
            no_grammar: Dialect::new(),
            linter,
            covered: OnceLock::new(),
            config,
        })
    }

    fn fixer<'a>(
        &'a self,
        rules: &'a [ErasedRule],
        reads_again: bool,
        is_covered: bool,
    ) -> Result<Fixer<'a>> {
        Ok(Fixer {
            linter: if is_covered {
                self.linter_of_covers()?
            } else {
                &self.linter
            },
            dialect: &self.dialect,
            rules,
            no_grammar: &self.no_grammar,
            reads_again,
            is_covered,
            passes: self
                .config
                .get("runaway_limit", "core")
                .as_int()
                .and_then(|limit| usize::try_from(limit).ok())
                .unwrap_or(1),
        })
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

    pub(super) fn lint(&self, path: &Path, source: &str) -> Result<Checked> {
        let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
        let tables = Tables::default();
        let (parsed, covers) = self.parse(&tables, path, text)?;
        let unread = covers
            .as_ref()
            .map_or_else(Vec::new, |covers| covers.unread(&parsed.source_str));
        let source = if covers.is_some() {
            parsed.source_str.clone()
        } else {
            String::new()
        };
        let linter = match &covers {
            Some(_) => self.linter_of_covers()?,
            None => &self.linter,
        };
        let file = linter
            .lint_parsed(&tables, parsed, false)
            .map_err(|error| anyhow!("{}", error.value))?;
        Ok(Checked {
            file,
            covers,
            source,
            unread,
        })
    }

    fn linter_of_covers(&self) -> Result<&Linter> {
        if let Some(linter) = self.covered.get() {
            return Ok(linter);
        }
        let mut config = self.config.clone();
        config.set_core_override("ignore_templated_areas", Value::Bool(false));
        let linter = with_rules(&config)?;
        Ok(self.covered.get_or_init(|| linter))
    }

    fn parse(
        &self,
        tables: &Tables,
        path: &Path,
        text: &str,
    ) -> Result<(ParsedString, Option<Covers>)> {
        let mut parsed = self.parse_with(tables, path, text, None)?;
        let dialect = self.config.dialect_kind();
        if parsed.violations.is_empty() && !cover::has_a_tag_that_splits(text, dialect)
            || !self.is_raw()
            || self.unparsed(&parsed.violations).too_large
        {
            return Ok((parsed, None));
        }
        let Some(covers) = cover::covers(&parsed.source_str, dialect) else {
            return Ok((parsed, None));
        };
        let covered = self.parse_with(tables, path, text, Some(&covers))?;
        if covered.violations.is_empty() && covered.tree.is_some() {
            return Ok((covered, Some(covers)));
        }
        let first = |parsed: &ParsedString| parsed.violations.iter().map(|one| one.line_no).min();
        if !parsed.violations.is_empty() && first(&covered) > first(&parsed) {
            parsed.violations = covered.violations;
        }
        Ok((parsed, None))
    }

    fn parse_with(
        &self,
        tables: &Tables,
        path: &Path,
        text: &str,
        covers: Option<&Covers>,
    ) -> Result<ParsedString> {
        let name = path.to_string_lossy().into_owned();
        let mut rendered = self
            .linter
            .render_string(text, name.clone(), &self.config)
            .map_err(|error| anyhow!("{}", error.value))?;
        if let Some(shown) = covers.and_then(|covers| covers.show(&rendered.source_str, &name)) {
            rendered.templated_file = shown;
        }
        rules::forget_the_last_file();
        Ok(engine::parse(
            &self.linter,
            &self.dialect,
            tables,
            name,
            rendered,
        ))
    }

    fn is_raw(&self) -> bool {
        let templater = self.config.get("templater", "core");
        templater.as_string().is_none_or(|name| name == "raw")
    }

    fn has_raw_text(&self, text: &str) -> bool {
        let count = |byte: u8| memchr::memchr_iter(byte, text.as_bytes()).count();
        let endings = count(b'\r');
        let pairs = memchr::memmem::find_iter(text.as_bytes(), b"\r\n").count();
        self.is_raw() && (endings == 0 || (endings == pairs && count(b'\n') == pairs))
    }

    pub(super) fn fix(&self, path: &Path, source: &str) -> Result<Rewritten> {
        self.fix_with(path, source, line_ending(source), |fixed| fixed)
    }

    fn fix_with(
        &self,
        path: &Path,
        source: &str,
        ending: &'static str,
        change: impl Fn(String) -> String,
    ) -> Result<Rewritten> {
        let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
        let mark = source.get(..source.len() - text.len()).unwrap_or("");
        let tables = Tables::default();
        let (parsed, covers) = self.parse(&tables, path, text)?;
        let Some(tree) = parsed.tree.filter(|_| parsed.violations.is_empty()) else {
            return Ok(Rewritten::Unparsed(self.unparsed(&parsed.violations)));
        };
        if covers.is_some() {
            rules::saw_covers();
        }
        let file = parsed.templated_file;
        let is_raw = covers.is_none() && self.has_raw_text(text);
        let trusted: Option<Vec<_>> = covers.as_ref().map(|covers| {
            let rules = self.rules.iter();
            rules
                .filter(|rule| covers.trusts_fixes_of(rule.code(), &parsed.source_str))
                .cloned()
                .collect()
        });
        let rules = trusted.as_ref().unwrap_or(&self.rules);
        let dialect = self.config.get_dialect();
        let dialect_kind = self.config.dialect_kind();
        let rewrite = |rules: &[ErasedRule]| -> Result<Rewritten> {
            let mut trail = Trail::new(text, dialect, self.case, self.placeholders());
            let tree = self.fixer(rules, is_raw, covers.is_some())?.fix(
                &tables,
                tree.clone(),
                &file,
                &mut trail,
            )?;
            let fixed = if is_raw {
                tree.raw().replace('\n', ending)
            } else {
                let patches = tree.iter_patches(&file);
                let (name, map) = (parsed.filename.clone(), parsed.newline_map.clone());
                let file =
                    LintedFile::new(name, patches, file.clone(), map, Vec::new(), false, None);
                patched(text, &file)
            };
            let ends_a_line = covers.is_some() && rules.iter().any(|rule| rule.code() == "LT12");
            let ended = ends_a_line
                .then(|| cover::with_one_last_line_end(&fixed, dialect_kind, ending))
                .flatten();
            let fixed = change(ended.unwrap_or(fixed));
            if fixed == text {
                return Ok(Rewritten::Text(source.to_owned()));
            }
            if let Some(difference) =
                guard::moved_cover(text, &fixed, dialect_kind, covers.is_some())
            {
                return Ok(Rewritten::Refused(difference));
            }
            Ok(match trail.finish(&fixed) {
                Ok(()) => Rewritten::Text([mark, &fixed].concat()),
                Err(difference) => Rewritten::Refused(difference),
            })
        };
        let result = rewrite(rules)?;
        if covers.is_none() || !matches!(result, Rewritten::Refused(_)) {
            return Ok(result);
        }
        let mut harmless = Vec::with_capacity(rules.len());
        for rule in rules {
            if !matches!(rewrite(std::slice::from_ref(rule))?, Rewritten::Refused(_)) {
                harmless.push(rule.clone());
            }
        }
        if harmless.len() == rules.len() {
            return Ok(result);
        }
        rewrite(&harmless)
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
            case: Case::Keywords,
            placeholders: setup.placeholders(),
            keywords: None,
        },
    )
}

#[cfg(test)]
mod tests;
