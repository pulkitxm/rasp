use std::path::Path;
use std::str::FromStr as _;
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Result, anyhow, bail};
use hashbrown::HashMap;
use sqruff_lib::core::config::{ConfigLoader, FluffConfig, Value};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::linter::linted_file::LintedFile;
use sqruff_lib_core::dialects::init::DialectKind;

use super::guard::{self, Allowed, Difference};
use super::rules;

const BYTE_ORDER_MARK: char = '\u{feff}';

pub(super) enum Fixed {
    Text(String),
    Unparsed(String),
    Refused(Difference),
}

pub(super) struct Setup {
    linter: Linter,
    config: FluffConfig,
    any_case: bool,
    comments_leave_statements: bool,
}

fn only_moves_text(code: &str) -> bool {
    code.starts_with("LT") || matches!(code, "CP01" | "CP04" | "JJ01")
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

pub(super) type Settings = HashMap<String, Value>;

pub(super) fn settings(path: &Path) -> Result<Settings> {
    let settings = ConfigLoader
        .try_load_config_up_to_path(path, None, false)
        .map_err(|error| anyhow!("{}", error.value))?;
    if let Some(Value::String(dialect)) = core(&settings, "dialect")
        && DialectKind::from_str(dialect).is_err()
    {
        bail!("the config of sqruff names the unknown dialect {dialect:?}");
    }
    Ok(settings)
}

pub(super) fn core<'a>(settings: &'a Settings, key: &str) -> Option<&'a Value> {
    settings.get("core")?.as_map()?.get(key)
}

fn has_inline_config(text: &str) -> bool {
    ["-- sqlfluff:", "-- sqruff:"]
        .iter()
        .any(|start| memchr::memmem::find(text.as_bytes(), start.as_bytes()).is_some())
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
        if has_inline_config(text) {
            let mut config = FluffConfig::new(settings, None, None);
            config
                .process_raw_file_for_config(text)
                .map_err(|error| anyhow!("{}", error.value))?;
            return Self::new(config, used_for).map(Arc::new);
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
        let has = |names: &[&str]| codes.iter().any(|code| names.contains(code));
        Ok(Self {
            any_case: has(&["CP02", "CP03", "CP05"]),
            comments_leave_statements: has(&["CV06"]),
            linter,
            config,
        })
    }

    pub(super) fn unparsed(&self, file: &LintedFile) -> Option<String> {
        let problem = file
            .violations()
            .iter()
            .find(|violation| violation.rule.is_none())?;
        Some(format!(
            "could not be parsed as {} SQL at line {}",
            self.config.dialect_kind().as_ref(),
            problem.line_no.max(1)
        ))
    }

    pub(super) fn lint(&self, path: &Path, source: &str) -> Result<LintedFile> {
        let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
        self.run(path, text, false)
    }

    fn run(&self, path: &Path, text: &str, fix: bool) -> Result<LintedFile> {
        self.linter
            .render_string(text, path.to_string_lossy().into_owned(), &self.config)
            .and_then(|rendered| self.linter.lint_rendered(rendered, fix))
            .map_err(|error| anyhow!("{}", error.value))
    }

    pub(super) fn fix(&self, path: &Path, source: &str) -> Result<Fixed> {
        let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
        rules::start_recording(only_moves_text);
        let linted = self.run(path, text, true);
        let changes = rules::take_recorded();
        let file = linted?;
        let unparsable_ok = self
            .config
            .get("fix_even_unparsable", "core")
            .as_bool()
            .unwrap_or(false);
        if file.has_parse_or_templating_errors() && !unparsable_ok {
            return Ok(Fixed::Unparsed(self.unparsed(&file).unwrap_or_else(|| {
                "has a template that could not be rendered".to_owned()
            })));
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
            any_case: self.any_case,
            comments_leave_statements: self.comments_leave_statements,
            changes,
        };
        Ok(match guard::compare(source, &fixed, &allowed) {
            Ok(()) => Fixed::Text(fixed),
            Err(difference) => Fixed::Refused(difference),
        })
    }
}

fn line_ending(text: &str) -> &'static str {
    let lines = memchr::memchr_iter(b'\n', text.as_bytes()).count();
    let pairs = memchr::memmem::find_iter(text.as_bytes(), b"\r\n").count();
    if pairs * 2 > lines { "\r\n" } else { "\n" }
}
