#![allow(dead_code, unused)]
#[path = "../../../src/tools/markdown/check.rs"]
mod check;
#[path = "../../../src/tools/markdown/code.rs"]
mod code;
#[path = "../../../src/tools/markdown/emphasis.rs"]
mod emphasis;
#[path = "../../../src/tools/markdown/headings.rs"]
mod headings;
#[path = "../../../src/tools/markdown/html.rs"]
mod html;
#[path = "../../../src/tools/markdown/lines.rs"]
mod lines;
#[path = "../../../src/tools/markdown/links.rs"]
mod links;
#[path = "../../../src/tools/markdown/lists.rs"]
mod lists;
#[path = "../../../src/tools/markdown/names.rs"]
mod names;
#[path = "../../../src/tools/markdown/options.rs"]
mod options;
#[path = "../../../src/tools/markdown/page.rs"]
mod page;
#[path = "../../../src/tools/markdown/remarks.rs"]
mod remarks;
#[path = "../../../src/tools/markdown/rules.rs"]
mod rules;
#[path = "../../../src/tools/markdown/tables.rs"]
mod tables;
#[path = "../../../src/tools/markdown/tokens.rs"]
mod tokens;

#[path = "../../../src/tools/setting.rs"]
mod setting;
mod tools {
    pub(crate) use crate::setting;
}
mod crash;
mod diagnostic {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
    #[serde(rename_all = "lowercase")]
    pub enum Severity {
        Off,
        Warn,
        Error,
    }
}

#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::io::Write;

fn main() {
    if let Ok(count) = std::env::var("CRASH") {
        return crash::search(std::env::var("SEED").unwrap().parse().unwrap(), count.parse().unwrap());
    }
    if let Ok(file) = std::env::var("TREE") {
        let text = std::fs::read_to_string(file).unwrap();
        let page = page::Page::new("", &text, &text);
        for (_, token) in page.tree.all() {
            let depth = std::iter::successors(token.parent, |above| page.tree.get(*above)?.parent).count();
            println!("{}{:?} {}:{}-{}:{}", "  ".repeat(depth), token.kind, token.start_line, page.column(token) + 1, token.end_line, page.end_column(token) + 1);
        }
        println!("-- events");
        let parsed = markdown::record(&text, &markdown::ParseOptions::gfm()).unwrap();
        for event in &parsed.events {
            println!("{:?} {:?} {}", event.kind, event.name, event.point.index);
        }
        println!("-- rasp\n{}", markdown::to_html_with_options(&text, &markdown::Options::gfm()).unwrap());
        println!("-- upstream\n{}", upstream::to_html_with_options(&text, &upstream::Options::gfm()).unwrap());
        return;
    }
    let mut args = std::env::args().skip(1);
    let config = std::fs::read_to_string(args.next().unwrap()).unwrap();
    let out = args.next().unwrap();
    let mut choice = check::Choice::default();
    choice.change(serde_json::from_str(&config).unwrap());
    let files: Vec<String> = std::io::stdin().lines().map_while(Result::ok).collect();
    let started = std::time::Instant::now();
    use rayon::prelude::*;
    let parts: Vec<String> = files
        .par_iter()
        .map(|file| {
            let mut text = String::new();
            let Ok(source) = std::fs::read_to_string(file) else { return text };
            for found in check::check(&source, &choice) {
                let id = rules::RULES[found.rule].id;
                text.push_str(&format!("{file}\t{}\t{id}\t{}\t{}\n", found.line, found.column, found.detail.replace(['\n', '\t'], " ")));
            }
            text
        })
        .collect();
    eprintln!("{} files in {:?}", files.len(), started.elapsed());
    if std::env::var_os("TIMES").is_some() {
        let sources: Vec<String> = files.iter().filter_map(|file| std::fs::read_to_string(file).ok()).collect();
        let mut times = Vec::new();
        for rule in rules::RULES {
            let mut alone = check::Choice::default();
            alone.change([(rule.id.to_owned(), serde_json::json!(true))].into_iter().collect());
            let started = std::time::Instant::now();
            let found: usize = sources.iter().map(|source| check::check(source, &alone).len()).sum();
            times.push((started.elapsed(), rule.id, found));
        }
        times.sort();
        eprintln!("TIMES alone on one thread: {times:?}");
    }
    std::fs::File::create(out).unwrap().write_all(parts.concat().as_bytes()).unwrap();
}
