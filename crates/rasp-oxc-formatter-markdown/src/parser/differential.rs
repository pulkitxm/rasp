use std::collections::BTreeMap;

use oxc_allocator::Allocator;

use crate::{
    generate::{Rng, Shape, document, soup, times_seen},
    parser::Parser,
};

const KINDS: &[&str] = &[
    "Blockquote(",
    "List(",
    "ContainerDirective(",
    "FootnoteDefinition(",
    "Table(",
    "HtmlBlock(",
    "HtmlInline(",
    "Liquid(",
    "CodeBlock(",
    "MathBlock(",
    "Definition(",
    "Link(",
    "Emphasis(",
];

fn compare(source: &str, case: &str, kinds: &mut BTreeMap<&'static str, usize>) {
    let allocator = oxc_markdown_parser::Allocator::default();
    let old = oxc_markdown_parser::Parser::new(&allocator, source).parse();
    let old = format!("{:?}", (old.root, old.diagnostics, old.blanks));
    let heads = times_seen("indented table head");
    let allocator = Allocator::default();
    let new = Parser::new(&allocator, source).parse();
    let new = format!("{:?}", (new.root, new.diagnostics, new.blanks));
    let reads_an_indented_table_head = times_seen("indented table head") > heads;
    assert!(
        old == new || reads_an_indented_table_head,
        "{case}: the parsers differ on {source:?}\nold: {old}\nnew: {new}"
    );
    for kind in KINDS {
        *kinds.entry(kind).or_default() += usize::from(new.contains(kind));
    }
}

fn run(name: &str, count: u64, generate: impl Fn(&mut Rng) -> String) {
    let mut kinds = BTreeMap::new();
    for seed in 0..count {
        let source = generate(&mut Rng::new(seed));
        compare(&source, &format!("{name} seed {seed}"), &mut kinds);
    }
    if name != "soup" {
        for (kind, documents) in kinds {
            assert!(documents > 20, "{name}: only {documents} documents hold {kind}");
        }
    }
}

#[test]
fn parses_nested_containers_like_the_old_parser() {
    run("mixed", 8_000, |rng| document(rng, Shape::Mixed));
}

#[test]
fn parses_nested_directives_like_the_old_parser() {
    run("directives", 6_000, |rng| document(rng, Shape::Directives));
}

#[test]
fn parses_inline_html_like_the_old_parser() {
    run("inline", 8_000, |rng| document(rng, Shape::Inline));
}

#[test]
fn parses_token_soup_like_the_old_parser() {
    run("soup", 12_000, soup);
}
