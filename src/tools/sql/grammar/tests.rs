use std::collections::BTreeSet;

use hashbrown::HashMap;
use sqruff_lib::core::config::{FluffConfig, Value};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib_core::dialects::Dialect;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::parser::Parser;
use sqruff_lib_core::parser::segments::Tables;
use sqruff_lib_core::templaters::TemplatedFile;

use super::fresh;

const DIALECTS: &[&str] = &[
    "ansi",
    "db2",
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

fn is_a_keyword(word: &str) -> bool {
    word.chars()
        .all(|letter| letter.is_ascii_uppercase() || letter.is_ascii_digit() || letter == '_')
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
        let (dialect, broken) = fresh(&config);
        assert_eq!(broken, Vec::<&str>::new(), "{name}");
        assert_eq!(missing(&dialect), BTreeSet::new(), "{name}");
        let words = missing(config.get_dialect()).into_iter();
        let no_words: Vec<_> = words.filter(|word| !is_a_keyword(word)).collect();
        assert_eq!(no_words, Vec::<String>::new(), "{name}");
    });
}

#[test]
fn statements_that_sqruff_cannot_read_are_read() {
    on_a_large_stack(|name| {
        let config = config(name);
        let dialect = fresh(&config).0;
        let mut wrong = Vec::new();
        for text in examples(include_str!("read.tsv"), name) {
            let now = reads(&config, &dialect, &text);
            if !now || reads(&config, config.get_dialect(), &text) {
                wrong.push((now, text.clone()));
            }
            for after in [";", ";\nSELECT 1;"] {
                let text = format!("{}{after}", text.trim_end().trim_end_matches(';'));
                if !reads(&config, &dialect, &text) {
                    wrong.push((false, text));
                }
            }
        }
        assert_eq!(wrong, Vec::new(), "{name}");
    });
}

#[test]
fn wrong_statements_stay_unread() {
    on_a_large_stack(|name| {
        let config = config(name);
        let dialect = fresh(&config).0;
        let wrong: Vec<_> = examples(include_str!("unread.tsv"), name)
            .filter(|text| reads(&config, &dialect, text))
            .collect();
        assert_eq!(wrong, Vec::<String>::new(), "{name}");
    });
}
