use std::{cell::Cell, ops::Range};

use oxc_allocator::Allocator;

use super::{containers_reached, visit};
use crate::{
    MarkdownFormatOptions, format,
    generate::Rng,
    parser::{
        Parser,
        ast::{Block, Root},
    },
};

fn old_join_tag_lines(
    root: &Root<'_>,
    source: &str,
    outside: &[(usize, usize)],
) -> Option<(String, Vec<(usize, usize)>)> {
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
                && before_tag.matches('>').count() <= before_text.matches('>').count();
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
    let copy = |joined: &mut String, moved: &mut Vec<_>, part: Range<usize>| {
        let known = outside.iter().filter(|(tag, _)| part.contains(tag));
        moved.extend(known.map(|(tag, depth)| (joined.len() + tag - part.start, *depth)));
        joined.push_str(&source[part]);
    };
    let mut copied = 0;
    for (next, tag, before_text, reached) in lines {
        copy(&mut joined, &mut moved, copied..next);
        joined.extend(before_text.chars().map(|c| if matches!(c, '>' | '\t') { c } else { ' ' }));
        if let Some(depth) = reached {
            moved.push((joined.len(), depth));
        }
        copied = tag;
    }
    copy(&mut joined, &mut moved, copied..source.len());
    (joined != source).then_some((joined, moved))
}

type Joined = (String, Vec<(usize, usize)>);

fn old_joins(source: &str) -> Joined {
    let (mut source, mut tags) = (source.to_owned(), Vec::new());
    loop {
        let allocator = Allocator::default();
        let root = Parser::new(&allocator, &source).parse().root;
        let Some((joined, moved)) = old_join_tag_lines(&root, &source, &tags) else {
            return (source, tags);
        };
        (source, tags) = (joined, moved);
    }
}

thread_local! {
    static OLD_ROUNDS: Cell<bool> = const { Cell::new(false) };
    static JOINED: Cell<usize> = const { Cell::new(0) };
}

pub fn in_old_rounds(source: &str) -> Option<Joined> {
    OLD_ROUNDS.get().then(|| old_joins(source)).inspect(|(_, tags)| JOINED.set(tags.len()))
}

fn formatted(source: &str, old: bool) -> Result<String, String> {
    OLD_ROUNDS.set(old);
    let allocator = Allocator::default();
    let formatted = format(&allocator, source, MarkdownFormatOptions::default());
    let printed = formatted.map(|formatted| formatted.print().map(|code| code.into_code()));
    OLD_ROUNDS.set(false);
    printed.map_err(|error| error.to_string())?.map_err(|error| error.to_string())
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
    for _ in 0..1 + rng.below(14) {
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
    let (mut joined, mut several) = (0, 0);
    let documents = seeds.end - seeds.start;
    for seed in seeds {
        let source = document(&mut Rng::new(seed));
        let old = formatted(&source, true);
        let tags = JOINED.get();
        assert_eq!(formatted(&source, false), old, "seed {seed}: {source:?}");
        joined += u64::from(tags > 0);
        several += u64::from(tags > 1);
    }
    assert!(joined > documents / 10 && several > documents / 50, "{joined} {several}");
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
        "> b\n<br>\n> |-|\n",
        "> 1. b\n<br>\nc\n",
        "- > b\n  <br>\n<br>\n",
        "> - [ ] b\n</b>\n",
        "> b\n<br>\n\n- c\n<br>\n",
    ] {
        let source = unit.repeat(100);
        assert_eq!(formatted(&source, false), formatted(&source, true), "{unit:?}");
        let allocator = Allocator::default();
        let folded = |source| Parser::new(&allocator, source).folding_tag_lines().parse().tag_lines;
        let (joined, _) = super::join_tag_lines(&folded(&source), &source, &[]).unwrap();
        let again = super::join_tag_lines(&folded(&joined), &joined, &[]);
        assert!(again.is_none(), "{unit:?} takes another round");
    }
}
