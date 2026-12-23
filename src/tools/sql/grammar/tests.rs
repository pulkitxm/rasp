use std::collections::BTreeSet;

use hashbrown::HashMap;
use sqruff_lib::core::config::{FluffConfig, Value};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib_core::dialects::Dialect;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::parser::Parser;
use sqruff_lib_core::parser::segments::Tables;
use sqruff_lib_core::templaters::TemplatedFile;

use super::broken;

const DIALECTS: &[&str] = &[
    "ansi",
    "duckdb",
    "mysql",
    "mariadb",
    "oracle",
    "postgres",
    "redshift",
    "sparksql",
    "databricks",
    "sqlite",
    "tsql",
];

fn config(dialect: &str) -> FluffConfig {
    let core = HashMap::from([("dialect".to_owned(), Value::String(dialect.into()))]);
    let settings = HashMap::from([("core".to_owned(), Value::Map(core))]);
    FluffConfig::new(settings, None, None)
}

fn missing(dialect: &Dialect) -> BTreeSet<String> {
    let errors = dialect.validation_errors();
    errors
        .iter()
        .map(|error| error.missing_reference().to_owned())
        .collect()
}

fn reads(config: &FluffConfig, dialect: &Dialect, text: &str) -> bool {
    let tables = Tables::default();
    let (words, errors) =
        Linter::lex_templated_file(&tables, TemplatedFile::from(text.to_owned()), dialect);
    let Some(words) = words.filter(|_| errors.is_empty()) else {
        return false;
    };
    let limits = Parser::from(config);
    let parser = Parser::new_with_limits(
        dialect,
        limits.indentation_config(),
        limits.max_parse_depth(),
        limits.max_parse_nodes(),
    );
    let unparsable = SyntaxSet::single(SyntaxKind::Unparsable);
    parser.parse(&tables, &words).is_ok_and(|tree| {
        tree.is_none_or(|tree| {
            tree.recursive_crawl(&unparsable, true, &SyntaxSet::EMPTY, true)
                .is_empty()
        })
    })
}

fn on_a_large_stack(test: fn(&str)) {
    std::thread::scope(|scope| {
        for dialect in DIALECTS {
            drop(
                std::thread::Builder::new()
                    .stack_size(64 << 20)
                    .spawn_scoped(scope, || test(dialect))
                    .unwrap(),
            );
        }
    });
}

fn examples(list: &'static str, dialect: &str) -> impl Iterator<Item = String> {
    list.lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(move |(name, _)| *name == dialect)
        .map(|(_, text)| text.replace("\\n", "\n"))
}

#[test]
fn every_rule_is_understood_and_refers_to_what_exists() {
    on_a_large_stack(|name| {
        let config = config(name);
        let mut dialect = config.get_dialect().clone();
        let before = missing(&dialect);
        assert_eq!(broken(&mut dialect), Vec::<&str>::new(), "{name}");
        let after = missing(&dialect);
        let new: Vec<_> = after.difference(&before).collect();
        assert_eq!(new, Vec::<&String>::new(), "{name}");
    });
}

#[test]
fn statements_that_sqruff_cannot_read_are_read() {
    on_a_large_stack(|name| {
        let config = config(name);
        let mut dialect = config.get_dialect().clone();
        drop(broken(&mut dialect));
        for text in examples(include_str!("read.tsv"), name) {
            assert!(reads(&config, &dialect, &text), "{name}: {text}");
            assert!(
                !reads(&config, config.get_dialect(), &text),
                "{name}: {text}"
            );
        }
    });
}

#[test]
fn wrong_statements_stay_unread() {
    on_a_large_stack(|name| {
        let config = config(name);
        let mut dialect = config.get_dialect().clone();
        drop(broken(&mut dialect));
        for text in examples(include_str!("unread.tsv"), name) {
            assert!(!reads(&config, &dialect, &text), "{name}: {text}");
        }
    });
}
