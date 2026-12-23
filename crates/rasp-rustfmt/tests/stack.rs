#![cfg(test)]
#![expect(
    clippy::arithmetic_side_effects,
    reason = "the numbers of this test are small"
)]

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
        std::thread::scope(|scope| {
            for part in 0..4 {
                _ = scope.spawn(move || {
                    for depth in (1..=4).map(|step| (step * 4 - part) * 800) {
                        for link in LINKS {
                            let text = format!(
                                "fn main() {{\n    let _ = {}x{}{};\n}}\n",
                                open.repeat(depth),
                                link.repeat(16_000),
                                close.repeat(depth)
                            );
                            _ = message(&text);
                        }
                    }
                });
            }
        });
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
