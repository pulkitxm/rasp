use std::fmt::Write as _;
use std::{env, fs};

use rasp_ruby::ast::Child;
use rasp_ruby::parse::parse;
use rasp_ruby::pattern::{Capture, Env, Pattern};
use rasp_ruby::source::Source;

fn show(capture: &Capture<'_>) -> String {
    match capture {
        Capture::One(Child::None) => "nil".to_owned(),
        Capture::One(Child::Node(n)) => {
            format!("{}@{}-{}", n.kind().name(), n.begin_pos(), n.end_pos())
        }
        Capture::One(Child::Sym(s)) => format!(":{s}"),
        Capture::One(Child::Str(s)) => format!("s{}", s.len()),
        Capture::One(Child::Int(_)) => "int".to_owned(),
        Capture::One(Child::Float(_)) => "float".to_owned(),
        Capture::Many(items) => {
            format!("[{}]", items.iter().map(show).collect::<Vec<_>>().join(" "))
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let text = fs::read_to_string(&args[1]).expect("patterns");
    let patterns: Vec<(&str, Pattern)> = text
        .split("\u{1}")
        .skip(1)
        .filter_map(|part| {
            let (name, body) = part.split_once('\n')?;
            Some((name, Pattern::new(body)))
        })
        .collect();
    for path in fs::read_to_string(&args[2]).expect("list").lines() {
        let Ok(raw) = fs::read_to_string(path) else {
            continue;
        };
        let src = Source::new(path, raw);
        let parsed = parse(&src, 31);
        let Some(root) = parsed.tree.root() else {
            continue;
        };
        println!("=== {path}");
        for node in root.each_node() {
            for (name, pattern) in &patterns {
                let env = Env::new(&|_, _, _| true, &[]);
                if let Some(captures) = pattern.run(Child::Node(node), env) {
                    let mut out = String::new();
                    for capture in &captures {
                        let _ = write!(out, " {}", show(capture));
                    }
                    println!(
                        "{name} {}@{}-{}{out}",
                        node.kind().name(),
                        node.begin_pos(),
                        node.end_pos()
                    );
                }
            }
        }
    }
}
