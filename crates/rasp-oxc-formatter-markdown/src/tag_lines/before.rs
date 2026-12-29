use std::ops::Range;

use oxc_allocator::Allocator;

use super::{MovedTag, containers_reached, fold_tag_lines, may_join, settle_tag_lines, visit};
use crate::{
    format::parse_source,
    generate::Rng,
    parser::ast::{Block, Root},
};

fn old_join_tag_lines(root: &Root<'_>, source: &str, outside: &[OldTag]) -> Option<OldJoined> {
    let mut tags = Vec::new();
    visit(&root.children, source, &mut Vec::new(), &mut |block, _| {
        if let Block::HtmlBlock(html) = block
            && html.kind == 7
        {
            let start = html.span.start as usize;
            let text = source[start..].trim_start_matches([' ', '\t']);
            tags.push(source.len() - text.len());
        }
    });
    if tags.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    visit(&root.children, source, &mut Vec::new(), &mut |block, containers| {
        let Block::Paragraph(paragraph) = block else { return };
        let Some(line_end) = source[paragraph.span.end as usize..].find('\n') else { return };
        let next = paragraph.span.end as usize + line_end + 1;
        let next_end = source[next..].find('\n').map_or(source.len(), |at| next + at);
        if let Some(&tag) = tags.iter().find(|&&tag| (next..next_end).contains(&tag)) {
            let start = paragraph.span.start as usize;
            let line_start = source[..start].rfind('\n').map_or(0, |at| at + 1);
            let before_text = &source[line_start..start];
            let before_tag = &source[next..tag];
            let opens_nothing = before_tag.chars().all(|c| matches!(c, ' ' | '\t' | '>'))
                && may_join(
                    source,
                    next..next_end,
                    tag,
                    before_text.matches('>').count(),
                    containers.iter().copied(),
                );
            if opens_nothing {
                lines.push((
                    next,
                    tag,
                    before_text,
                    containers_reached(before_tag, containers.iter().copied()),
                ));
            }
        }
    });
    let mut joined = String::with_capacity(source.len());
    let mut moved = Vec::new();
    let copy =
        |joined: &mut String, moved: &mut Vec<_>, part: Range<usize>| {
            let known = outside.iter().filter(|tag| part.contains(&tag.0));
            moved.extend(known.map(|(tag, before, depth)| {
                (joined.len() + tag - part.start, before.clone(), *depth)
            }));
            joined.push_str(&source[part]);
        };
    let mut copied = 0;
    for (next, tag, before_text, reached) in lines {
        copy(&mut joined, &mut moved, copied..next);
        joined.extend(before_text.chars().map(|c| if matches!(c, '>' | '\t') { c } else { ' ' }));
        moved.push((joined.len(), source[next..tag].to_owned(), reached));
        copied = tag;
    }
    copy(&mut joined, &mut moved, copied..source.len());
    (joined != source).then_some((joined, moved))
}

type OldTag = (usize, String, Option<usize>);

type OldJoined = (String, Vec<OldTag>);

fn old_joins(source: &str) -> OldJoined {
    let (mut source, mut tags) = (source.to_owned(), Vec::new());
    loop {
        let allocator = Allocator::default();
        let root = parse_source(&allocator, &source).root;
        let Some((joined, moved)) = old_join_tag_lines(&root, &source, &tags) else {
            return (source, tags);
        };
        (source, tags) = (joined, moved);
    }
}

fn without_prefixes(source: &str) -> Vec<&str> {
    source.split('\n').map(|line| line.trim_start_matches([' ', '\t', '>'])).collect()
}

fn without_blanks(source: &str) -> String {
    source.chars().filter(|c| !matches!(c, ' ' | '\t')).collect()
}

fn new_joins(source: &str, exact_bytes: usize) -> OldJoined {
    let allocator = Allocator::default();
    let source = allocator.alloc_str(source);
    let ret = parse_source(&allocator, source);
    let (joined, tags, _) = settle_tag_lines(&allocator, source, ret, exact_bytes);
    let old_tag = |tag: &MovedTag<'_>| (tag.at, tag.before.to_owned(), tag.depth);
    (joined.to_owned(), tags.iter().map(old_tag).collect())
}

const PREFIXES: &[&str] = &[
    "",
    "",
    "",
    "",
    "",
    "> ",
    "> ",
    ">",
    "> > ",
    ">> ",
    "> - ",
    "- ",
    "- ",
    "* ",
    "1. ",
    "10. ",
    "- - ",
    "- > ",
    "- [ ] ",
    "[^a]: ",
    "[^longer]: ",
    "  ",
    "   ",
    "    ",
    "      ",
    "\t",
    " ",
    ">\t",
    "-\t",
    ">   ",
    ">     ",
];

const TEXTS: &[&str] = &[
    "<br>",
    "<br>",
    "<br>",
    "<br/>",
    "</b>",
    "<img src=\"c\">",
    "<br>  ",
    "<br> x",
    "<div>",
    "a",
    "a",
    "a",
    "b c  ",
    "",
    "",
    "[a]: b",
    "[a]:",
    "[a]",
    "[a]: b \"t",
    "\"",
    "t\"",
    "[a](b)",
    "---",
    "===",
    "# h",
    "```",
    "|-|",
    "| a |",
    ":::",
    ":::note",
    "{% if a %}",
    "$$",
    "<!-- c",
    "-->",
    "\u{e9}",
];

const PLAIN: &[&str] = &["", "", "", "> ", "> ", "- ", "- ", "  ", "> - ", "> > ", "1. ", "- > "];
const TAGS: &[&str] = &["<br>", "<br>", "<br>", "</b>", "a", "a", "b", "[a]: b", "[a]:", "", "|-|"];

fn document(rng: &mut Rng) -> String {
    let (prefixes, texts) = if rng.chance(60) { (PLAIN, TAGS) } else { (PREFIXES, TEXTS) };
    let mut source = String::new();
    if rng.chance(20) {
        source.push_str("> b\n");
        source.push_str(&"<br>\n".repeat(16 + rng.below(24)));
    }
    for _ in 0..=rng.below(14) {
        source.push_str(rng.pick(prefixes));
        source.push_str(rng.pick(texts));
        source.push('\n');
    }
    if rng.chance(20) {
        source.pop();
    }
    source
}

fn compare(seeds: Range<u64>) {
    let (mut joined, mut several, mut others) = (0, 0, 0);
    let documents = seeds.end - seeds.start;
    for seed in seeds {
        let source = document(&mut Rng::new(seed));
        let old = old_joins(&source);
        assert_eq!(new_joins(&source, usize::MAX), old, "seed {seed}: {source:?}");
        let (folded, _) = new_joins(&source, 0);
        assert_eq!(without_prefixes(&folded), without_prefixes(&source), "seed {seed}");
        others += u64::from(without_blanks(&folded) != without_blanks(&old.0));
        joined += u64::from(!old.1.is_empty());
        several += u64::from(old.1.len() > 1);
    }
    assert!(joined > documents / 10 && several > documents / 50, "{joined} {several}");
    assert!(others <= documents / 500, "folding joins {others} of {documents} in other ways");
}

#[test]
fn tag_lines_are_joined_like_the_old_rounds_did() {
    compare(0..20_000);
}

#[test]
fn more_tag_lines_are_joined_like_the_old_rounds_did() {
    compare(20_000..40_000);
}

#[test]
#[ignore = "a longer run for changes to this code"]
fn far_more_tag_lines_are_joined_like_the_old_rounds_did() {
    std::thread::scope(|scope| {
        for part in 1..5 {
            scope.spawn(move || compare(part * 1_000_000..part * 1_000_000 + 200_000));
        }
    });
}

#[test]
fn many_tag_lines_are_joined_like_the_old_rounds_did() {
    for unit in [
        "> b\n<br>\n",
        ">   b\n<br>\n",
        "- b\n<br>\n",
        "> - b\n> <br>\n<br>\n",
        "> [a](b)\n<br>\n",
        "> [a]:\n<br>\n",
        "> [a]: b\n<br>\n",
        "> [a]: b \"x\n<br>\n",
        "> [a]: b \"x\"\n<br>\n",
        "> b\n<br>\n> |-|\n",
        "> 1. b\n<br>\nc\n",
        "- > b\n  <br>\n<br>\n",
        "> - [ ] b\n</b>\n",
        "> b\n<br>\n\n- c\n<br>\n",
    ] {
        let source = unit.repeat(100);
        assert_eq!(new_joins(&source, 0), old_joins(&source), "{unit:?}");
        for source in [source.clone(), format!("a\n<br>\n|-|\n\n{source}")] {
            let folded = fold_tag_lines(&Allocator::default(), &source, &[]).is_some();
            let joins = old_joins(&source).0 != source;
            let table_in_the_way = unit.contains("|-|");
            assert_eq!(folded, joins && !table_in_the_way, "{unit:?}");
        }
    }
}
