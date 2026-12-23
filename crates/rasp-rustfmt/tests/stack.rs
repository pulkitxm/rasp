#![cfg(test)]

use rasp_rustfmt::{Config, declared_modules, format};

const LINKS: [&str; 12] = [
    " + y", " && y", " = y", " as u8", ".y()", ".y", ".0", "[0]", "()", "?", ".await", "{}.y",
];

fn message(text: &str) -> Option<String> {
    let error = format(text, &Config::default()).err()?;
    assert!(!error.message.contains("the formatter failed"), "{error}");
    Some(error.message)
}

#[test]
fn endless_chains_are_refused() {
    for link in LINKS {
        for amount in [16_000, 20_000, 2_000_000] {
            let text = format!("fn main() {{\n    let _ = x{};\n}}\n", link.repeat(amount));
            let refused = message(&text);
            assert!(amount == 16_000 || refused.is_some(), "{amount} of {link}");
            let is_nested = refused.is_some_and(|message| message.contains("nested too deeply"));
            assert!(amount > 16_000 || !is_nested, "{amount} of {link}");
        }
    }
}

fn deep_chains(open: &str, close: &str, links: &[&str]) {
    let depths: &[usize] = if close.is_empty() {
        &[
            800, 1_600, 3_200, 4_800, 6_400, 8_000, 9_600, 11_200, 12_800,
        ]
    } else {
        &[300, 600, 900, 990]
    };
    for &depth in depths {
        for link in links {
            let text = format!(
                "fn main() {{\n    let _ = {}x{}{};\n}}\n",
                open.repeat(depth),
                link.repeat(16_000),
                close.repeat(depth)
            );
            _ = message(&text);
        }
    }
}

#[test]
fn a_chain_at_the_end_of_the_stack_never_crashes() {
    for (open, close) in [
        ("!", ""),
        ("|| ", ""),
        ("|| { ", " }"),
        ("&", ""),
        ("f(", ")"),
    ] {
        let start = std::time::Instant::now();
        std::thread::scope(|scope| {
            for links in LINKS.chunks(3) {
                _ = scope.spawn(move || deep_chains(open, close, links));
            }
        });
        println!("{open} {:?}", start.elapsed());
    }
}

#[test]
fn deep_modules_are_read_with_the_same_stack() {
    for (open, close) in [
        ("mod a {", "}"),
        ("(", ")"),
        ("cfg_if! { {", "} }"),
        ("#[cfg_attr(a, cfg_attr(", "))]"),
    ] {
        for depth in [1_000, 4_000, 5_000, 2_000_000] {
            let text = format!(
                "mod first;\n{}{}\nmod last;\n",
                open.repeat(depth),
                close.repeat(depth)
            );
            let modules = declared_modules(&text);
            assert_eq!(modules.formatted.len(), 2, "{open} {depth}");
        }
    }
}
