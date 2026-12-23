use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use sqruff_lib::core::config::{FluffConfig, Value};
use sqruff_lib::core::linter::common::{ParsedString, ParsedVariant, RenderedFile};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib_core::dialects::Dialect;
use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::errors::SQLParseError;
use sqruff_lib_core::helpers::ToMatchable as _;
use sqruff_lib_core::parser::Parser;
use sqruff_lib_core::parser::node_matcher::NodeMatcher;
use sqruff_lib_core::parser::parsers::StringParser;
use sqruff_lib_core::parser::segments::{ErasedSegment, Tables};
use sqruff_lib_core::templaters::TemplatedFile;

use super::super::config::{is_guess, reads_more};
use super::super::grammar;

const NO_WORD: &str = "\u{0}";
const MOST_TRIALS: usize = 32;

thread_local! {
    static ASKED: Cell<bool> = const { Cell::new(false) };
    static TRIALS: RefCell<Vec<Trial>> = const { RefCell::new(Vec::new()) };
}

pub(super) const INCOMPLETE: &[DialectKind] = &[
    DialectKind::Bigquery,
    DialectKind::Doris,
    DialectKind::Duckdb,
    DialectKind::Greenplum,
    DialectKind::Oracle,
    DialectKind::Postgres,
    DialectKind::Redshift,
    DialectKind::Snowflake,
    DialectKind::Sqlite,
    DialectKind::Starrocks,
    DialectKind::Trino,
];

struct Trial {
    dialect: Arc<Dialect>,
    section: Option<Value>,
    more: bool,
}

impl Trial {
    fn new(config: &FluffConfig) -> Option<Self> {
        let kind = config.dialect_kind();
        let section = config.dialect_section(kind).cloned();
        if reads_more(config) {
            return Some(Self {
                dialect: grammar::extended(config),
                section,
                more: true,
            });
        }
        let mut own = config.clone();
        own.override_dialect(kind).ok()?;
        let mut dialect = own.get_dialect().clone();
        dialect.add(missing(&dialect).into_iter().map(|name| {
            let probe = NodeMatcher::new(SyntaxKind::Keyword, |_| {
                ASKED.set(true);
                StringParser::new(NO_WORD, SyntaxKind::Keyword).to_matchable()
            });
            (Cow::Owned(name), probe.to_matchable().into())
        }));
        Some(Self {
            dialect: Arc::new(dialect),
            section,
            more: false,
        })
    }

    fn is_for(&self, config: &FluffConfig) -> bool {
        let kind = config.dialect_kind();
        self.dialect.name() == kind
            && self.more == reads_more(config)
            && self.section.as_ref() == config.dialect_section(kind)
    }

    fn cannot(&self) -> String {
        format!(
            "has a statement that sqruff cannot parse as {} SQL",
            self.dialect.name().as_ref()
        )
    }

    fn parse(
        &self,
        tables: &Tables,
        text: TemplatedFile,
        config: &FluffConfig,
    ) -> Result<ParsedVariant, String> {
        let mut variant = ParsedVariant {
            tree: None,
            violations: Vec::new(),
            templated_file: text.clone(),
        };
        if !text.is_templated() {
            return Ok(variant);
        }
        let (words, errors) = Linter::lex_templated_file(tables, text, &self.dialect);
        variant
            .violations
            .extend(errors.into_iter().map(Into::into));
        let Some(words) = words else {
            return Ok(variant);
        };
        let guess = is_guess(config);
        if guess && words.windows(2).any(splits_a_name) {
            return Err(format!(
                "has a name with a quote in it, which sqruff reads as two names in {} SQL",
                self.dialect.name().as_ref()
            ));
        }
        let parser = Parser::from(config);
        let parser = Parser::new_with_limits(
            &self.dialect,
            parser.indentation_config(),
            parser.max_parse_depth(),
            parser.max_parse_nodes(),
        );
        let parsed = parser.parse(tables, &words);
        if ASKED.get() {
            return Err(self.cannot());
        }
        match parsed {
            Ok(tree) => variant.tree = tree,
            Err(mut error) => {
                if error.segment.is_none() {
                    error.segment = words.iter().find(|word| word.is_code()).cloned();
                }
                variant.violations.push(error.into());
            }
        }
        if let Some(tree) = &variant.tree {
            if guess && self.dialect.name() == DialectKind::Tsql && calls_barely(tree, self.more) {
                return Err(
                    "calls a procedure without `EXEC`, so rasp does not choose tsql for it"
                        .to_owned(),
                );
            }
            let unread = tree.recursive_crawl(
                &SyntaxSet::single(SyntaxKind::Unparsable),
                true,
                &SyntaxSet::EMPTY,
                true,
            );
            let errors = unread.into_iter().map(|part| SQLParseError {
                description: "Unparsable section".to_owned(),
                segment: Some(part),
            });
            variant.violations.extend(errors.map(Into::into));
        }
        Ok(variant)
    }
}

pub(super) fn missing(dialect: &Dialect) -> BTreeSet<String> {
    let errors = dialect.validation_errors();
    errors
        .iter()
        .map(|error| error.missing_reference().to_owned())
        .collect()
}

fn calls_barely(tree: &ErasedSegment, only_starts_a_batch: bool) -> bool {
    let calls = tree.recursive_crawl(
        &SyntaxSet::single(SyntaxKind::ExecuteScriptStatement),
        true,
        &SyntaxSet::EMPTY,
        true,
    );
    calls.iter().any(|call| {
        let raw = call.raw();
        let name = raw.split_whitespace().next().unwrap_or_default();
        let word = name.split(['(', '@', '[', '"']).next().unwrap_or_default();
        let is_exec = ["exec", "execute"]
            .iter()
            .any(|known| word.eq_ignore_ascii_case(known));
        let names_a_procedure = name.contains('.')
            || ["sp_", "xp_"].iter().any(|start| {
                let head = name.get(..start.len());
                head.is_some_and(|head| head.eq_ignore_ascii_case(start))
            });
        !(is_exec || only_starts_a_batch && names_a_procedure)
    })
}

fn splits_a_name(pair: &[ErasedSegment]) -> bool {
    pair.iter()
        .all(|word| word.is_type(SyntaxKind::DoubleQuote))
}

pub(crate) fn parse(
    linter: &Linter,
    config: &FluffConfig,
    path: &Path,
    rendered: RenderedFile,
    tables: &Tables,
) -> Result<ParsedString, String> {
    let kind = config.dialect_kind();
    let needs_a_trial = is_guess(config) || reads_more(config) || INCOMPLETE.contains(&kind);
    if !needs_a_trial || !rendered.templater_violations.is_empty() {
        return Ok(linter.parse_rendered(tables, rendered));
    }
    TRIALS.with_borrow_mut(|trials| {
        let at = trials.iter().position(|trial| trial.is_for(config));
        let at = if let Some(at) = at {
            at
        } else {
            let Some(trial) = Trial::new(config) else {
                return Ok(linter.parse_rendered(tables, rendered));
            };
            if trials.len() >= MOST_TRIALS {
                trials.clear();
            }
            trials.push(trial);
            trials.len() - 1
        };
        let Some(trial) = trials.get(at) else {
            return Ok(linter.parse_rendered(tables, rendered));
        };
        ASKED.set(false);
        let others = rendered.alternate_templated_files.into_iter();
        let others: Result<Vec<_>, _> = others
            .map(|text| trial.parse(tables, text, config))
            .collect();
        let first = trial.parse(tables, rendered.templated_file, config);
        if ASKED.get() {
            drop(trials.swap_remove(at));
        }
        let (others, first) = (others?, first?);
        Ok(ParsedString {
            tree: first.tree,
            violations: first.violations,
            templated_file: first.templated_file,
            filename: path.to_string_lossy().into_owned(),
            source_str: rendered.source_str,
            newline_map: rendered.newline_map,
            config: config.clone(),
            alternate_variants: others,
        })
    })
}
