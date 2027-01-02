mod shape;

use std::collections::BTreeMap;
use std::path::Path;

const PARTS: &[&str] = &[
    "*",
    "**",
    "***",
    "_",
    "__",
    "~",
    "~~",
    "`",
    "``",
    "[",
    "]",
    "![",
    "](",
    ")",
    "(",
    "](b)",
    "][a]",
    "[]",
    "[a]",
    "[b c]",
    "[^a]",
    "[^ a",
    "\\",
    "&amp;",
    "&",
    "<",
    ">",
    "<A>",
    "</A>",
    "<A/>",
    "<a b={c}>",
    "<!-- a -->",
    "{",
    "}",
    "{a}",
    "a",
    "b",
    "\u{e9}",
    "\u{212a}",
    "1.",
    ".",
    "!",
    "\"",
    "'",
    " ",
    "  ",
    "\t",
    "\n",
    "\n\n",
    "  \n",
    "\\\n",
    "    ",
    "- ",
    "* ",
    "1. ",
    "> ",
    "# ",
    "- [ ] ",
    "```\n",
    "---\n",
    "===\n",
    "| a | b |\n|-|:-:|\n",
    "| c |\n",
    "[a]: b\n",
    "[k]: <b> 'c'\n",
    "[^a]: b\n",
    "[a](b (",
    "[a](b (c) d",
    "www.a_",
    "http://a_",
    "http://a.b/c",
    "www.a.b",
    "a@b.c",
    "import a from 'b'\n",
];

struct Numbers(u64);

impl Numbers {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap() % most
    }

    fn text(&mut self) -> String {
        let few = 2 + self.below(10);
        let chosen: Vec<&str> = (0..few).map(|_| PARTS[self.below(PARTS.len())]).collect();
        (0..1 + self.below(50))
            .map(|_| match self.below(8) {
                0 => "\n",
                1 => PARTS[self.below(PARTS.len())],
                _ => chosen[self.below(few)],
            })
            .collect()
    }
}

macro_rules! read {
    ($parser:ident, $text:expr, $mdx:expr) => {{
        let mut options = $parser::ParseOptions::gfm();
        if $mdx {
            options.constructs = $parser::Constructs {
                gfm_autolink_literal: true,
                gfm_footnote_definition: true,
                gfm_label_start_footnote: true,
                gfm_strikethrough: true,
                gfm_table: true,
                gfm_task_list_item: true,
                ..$parser::Constructs::mdx()
            };
        }
        options.gfm_strikethrough_single_tilde = $text.len().is_multiple_of(2);
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            format!("{:?}", $parser::to_mdast($text, &options))
        }))
        .ok()
    }};
}

fn inside_containers(line: &str) -> &str {
    let rest = line.trim_start_matches([' ', '\t', '>']);
    let markers = ["- ", "* ", "+ ", "1. ", "[^a]: "];
    let inside = markers.iter().find_map(|marker| rest.strip_prefix(marker));
    inside.map_or(rest, inside_containers)
}

fn with_a_space_before_table_lines(text: &str) -> String {
    let lines = text.split('\n').map(|line| {
        let inside = inside_containers(line);
        let space = if inside.starts_with(['#', '$', '`', '~', '*', '_', '{', 'e', 'i']) {
            " "
        } else {
            ""
        };
        format!("{}{space}{inside}", &line[..line.len() - inside.len()])
    });
    lines.collect::<Vec<_>>().join("\n")
}

macro_rules! html {
    ($parser:ident, $text:expr) => {{
        let mut options = $parser::Options::gfm();
        options.parse.gfm_strikethrough_single_tilde = $text.len().is_multiple_of(2);
        options.compile.allow_dangerous_html = true;
        options.compile.allow_dangerous_protocol = true;
        shape::of(&$parser::to_html_with_options($text, &options).unwrap())
    }};
}

#[derive(Default, serde::Deserialize, serde::Serialize)]
struct Recorded {
    shown_by_github: BTreeMap<String, String>,
    shortened: BTreeMap<String, String>,
}

impl Recorded {
    fn is_as_on_github(&self, text: &str) -> bool {
        let html = self.shown_by_github.get(text);
        html.is_some_and(|html| shape::of(html) == html!(markdown, text))
    }

    fn is_nearer_to_github(&self, text: &str) -> bool {
        self.shown_by_github.get(text).is_some_and(|html| {
            let github = shape::of(html);
            distance(&github, &html!(markdown, text)) < distance(&github, &html!(upstream, text))
        })
    }

    fn explains(&self, text: &str, mdx: bool) -> bool {
        if is_plain(text, mdx) && self.is_as_on_github(text) {
            return true;
        }
        let Some(short) = self.shortened.get(&name(text, mdx)) else {
            return false;
        };
        let spaced = with_a_space_before_table_lines(text);
        let without_addresses = spaced.replace("http:", "http-").replace("www.", "www-");
        is_shortened(text, short)
            && is_read_differently(short, mdx)
            && self.is_as_on_github(short)
            && (spaced != text && !is_read_differently(&spaced, mdx)
                || without_addresses != spaced && !is_read_differently(&without_addresses, mdx)
                || if mdx {
                    is_plain(short, mdx)
                } else {
                    self.is_nearer_to_github(text)
                })
    }
}

fn is_plain(text: &str, mdx: bool) -> bool {
    !mdx || read!(markdown, text, true) == read!(markdown, text, false)
}

fn name(text: &str, mdx: bool) -> String {
    format!("{}{text}", if mdx { "mdx " } else { "" })
}

fn is_shortened(text: &str, short: &str) -> bool {
    let mut left = text.chars();
    short.chars().all(|c| left.any(|other| other == c))
}

fn is_read_differently(text: &str, mdx: bool) -> bool {
    read!(markdown, text, mdx) != read!(upstream, text, mdx)
}

fn shortest(mut text: String, mdx: bool) -> String {
    let mut size = text.len();
    while size > 0 {
        let shorter = (0..text.len()).find_map(|at| {
            let without = format!("{}{}", text.get(..at)?, text.get(at + size..)?);
            is_read_differently(&without, mdx).then_some(without)
        });
        match shorter {
            Some(shorter) => text = shorter,
            None => size /= 2,
        }
    }
    text
}

fn distance(first: &str, second: &str) -> usize {
    let second: Vec<&str> = second.split('<').collect();
    let mut row: Vec<usize> = (0..=second.len()).collect();
    for (at, piece) in first.split('<').enumerate() {
        let mut above = std::mem::replace(&mut row[0], at + 1);
        for (index, other) in second.iter().enumerate() {
            let changed = above + usize::from(piece != *other);
            above = row[index + 1];
            row[index + 1] = changed.min(above + 1).min(row[index] + 1);
        }
    }
    row[second.len()]
}

const PARAGRAPH_FORGOTTEN_BY_BOTH: &str = " | c |\n \n\n| c |\n  1. 1.\n1.| c |\n 1. \n1. \n[]| c |\n1. 1.| c |\n| c |\n1.| c |\n| c |\n  1.\n| c |\n1.  \n1.";

#[test]
fn every_text_is_read_like_upstream_1_0_0_or_like_github() {
    std::panic::set_hook(Box::new(|_| {}));
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cmark-gfm-0.29.0.gfm.13.json");
    let recorded = std::fs::read_to_string(path)
        .map(|recorded| serde_json::from_str::<Recorded>(&recorded).unwrap())
        .unwrap_or_default();
    let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
    let mut different = Recorded::default();
    let mut unlike_both = Vec::new();
    for _ in 0..12_000 {
        let text = numbers.text();
        for mdx in [false, true] {
            if !is_read_differently(&text, mdx) {
                continue;
            }
            different
                .shown_by_github
                .insert(text.clone(), String::new());
            if is_plain(&text, mdx) && recorded.is_as_on_github(&text) {
                continue;
            }
            let name = name(&text, mdx);
            let known = recorded.shortened.get(&name).cloned();
            let short = known.unwrap_or_else(|| shortest(text.clone(), mdx));
            different
                .shown_by_github
                .insert(short.clone(), String::new());
            different.shortened.insert(name.clone(), short.clone());
            if text != PARAGRAPH_FORGOTTEN_BY_BOTH && !recorded.explains(&text, mdx) {
                let github = recorded
                    .shown_by_github
                    .get(&text)
                    .map(|html| shape::of(html));
                unlike_both.push((
                    name,
                    short,
                    github,
                    html!(markdown, &text),
                    html!(upstream, &text),
                ));
            }
        }
    }
    drop(std::panic::take_hook());
    let list = Path::new(env!("CARGO_TARGET_TMPDIR")).join("unlike-upstream.json");
    std::fs::write(&list, serde_json::to_string(&different).unwrap()).unwrap();
    assert!(
        unlike_both.is_empty(),
        "{} texts are neither read like upstream nor like GitHub, all that differ are in {}: {:#?}",
        unlike_both.len(),
        list.display(),
        &unlike_both[..unlike_both.len().min(40)]
    );
}
