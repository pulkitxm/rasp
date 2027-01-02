use std::panic::{AssertUnwindSafe, catch_unwind};

use rayon::prelude::*;

const PARTS: [&str; 62] = [
    "a", "b", " ", "  ", "    ", "\t", "\n", "\n", "\n", "\n\n", "* ", "- ", "+ ", "1. ", "2) ", "> ", "# ", "## ",
    "```", "```\n", "~~~", "$$", "$$\n", "`", "$", "*", "**", "_", "~", "~~", "[", "]", "(", ")", "![", "[^a]", "[^a]: ",
    "[a]: b", "|", "| a |", "|-|", "\n|-|\n", "---", "***", "===", "<", ">", "<!--", "-->", "<a>", "</a>", "<A", "{", "}",
    "{a}", "import a from 'b'", "export ", "http://a.b", "www.a.b", "a@b.c", "&amp;", "\\",
];

fn options(is_mdx: bool) -> markdown::ParseOptions {
    let mut options = markdown::ParseOptions::gfm();
    if is_mdx {
        options.constructs = markdown::Constructs {
            gfm_autolink_literal: true,
            gfm_footnote_definition: true,
            gfm_label_start_footnote: true,
            gfm_strikethrough: true,
            gfm_table: true,
            gfm_task_list_item: true,
            ..markdown::Constructs::mdx()
        };
        options.mdx_esm_parse = Some(Box::new(|_| markdown::MdxSignal::Ok));
    }
    options
}

fn upstream_options(is_mdx: bool) -> upstream::ParseOptions {
    let mut options = upstream::ParseOptions::gfm();
    if is_mdx {
        options.constructs = upstream::Constructs {
            gfm_autolink_literal: true,
            gfm_footnote_definition: true,
            gfm_label_start_footnote: true,
            gfm_strikethrough: true,
            gfm_table: true,
            gfm_task_list_item: true,
            ..upstream::Constructs::mdx()
        };
        options.mdx_esm_parse = Some(Box::new(|_| upstream::MdxSignal::Ok));
    }
    options
}

thread_local! {
    static PLACE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn upstream_crashes(way: usize, text: &str) -> bool {
    catch_unwind(AssertUnwindSafe(|| drop(upstream::to_mdast(text, &upstream_options(way == 0))))).is_err()
}

fn crashes(way: usize, text: &str, choice: &crate::check::Choice) -> bool {
    catch_unwind(AssertUnwindSafe(|| match way {
        0 | 1 => drop(markdown::to_mdast(text, &options(way == 0))),
        _ => drop(crate::check::check(text, choice)),
    }))
    .is_err()
}

pub fn search(seed: u64, count: u64) {
    std::panic::set_hook(Box::new(|info| {
        let place = info.location().map(|place| format!("{}:{}", place.file(), place.line())).unwrap_or_default();
        let text = info.payload_as_str().unwrap_or_default().lines().next().unwrap_or_default().to_owned();
        PLACE.set(format!("{place} {text}"));
    }));
    for (way, name) in ["mdx", "md", "rules"].into_iter().enumerate() {
        let mut found: Vec<Vec<&str>> = (0..count)
            .into_par_iter()
            .filter_map(|at| {
                let mut state = (seed << 40 ^ at).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
                let mut next = || {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    (state >> 20) as usize
                };
                let length = 2 + next() % 10;
                let mut parts: Vec<&str> = (0..length).map(|_| PARTS[next() % PARTS.len()]).collect();
                let mut choice = crate::check::Choice::default();
                choice.change(serde_json::from_str(r#"{"default": true}"#).unwrap());
                if !crashes(way, &parts.concat(), &choice) {
                    return None;
                }
                let mut index = 0;
                while index < parts.len() {
                    let removed = parts.remove(index);
                    if crashes(way, &parts.concat(), &choice) {
                        index = 0;
                    } else {
                        parts.insert(index, removed);
                        index += 1;
                    }
                }
                Some(parts)
            })
            .collect();
        println!("== {name}: {} of {count} texts crash", found.len());
        found.sort_by_key(|parts| (parts.len(), parts.concat()));
        found.dedup_by_key(|parts| parts.concat());
        let choice = crate::check::Choice::default();
        let mut by_place = std::collections::BTreeMap::<(String, bool), Vec<String>>::new();
        for parts in &found {
            let text = parts.concat();
            crashes(way, &text, &choice);
            let place = PLACE.take();
            by_place.entry((place, upstream_crashes(way, &text))).or_default().push(text);
        }
        for ((place, is_upstream), texts) in by_place {
            println!("-- {} texts, upstream crashes too: {is_upstream}, {place}", texts.len());
            for text in texts.iter().take(12) {
                println!("{text:?}");
            }
        }
    }
}
