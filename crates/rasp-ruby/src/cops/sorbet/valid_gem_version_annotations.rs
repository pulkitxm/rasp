use crate::cop::{Cop, CopDef, Cx};

pub static COP: CopDef = CopDef {
    make: |_| Box::new(ValidGemVersionAnnotations),
    ..CopDef::new("Sorbet/ValidGemVersionAnnotations")
};

crate::regexes! {
    VERSION = r"\A\s*([0-9]+(?>\.[0-9a-zA-Z]+)*(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?)?\s*\z";
}

const OPERATORS: [&str; 7] = ["=", "!=", ">", ">=", "<", "<=", "~>"];

struct ValidGemVersionAnnotations;

fn is_valid(requirement: &str) -> bool {
    let mut parts = requirement.split_whitespace();
    let operator = parts.next().unwrap_or_default();
    OPERATORS.contains(&operator) && VERSION.is_match(parts.next().unwrap_or_default())
}

fn requirements(text: &str) -> Vec<&str> {
    let parts = text.split(',').enumerate();
    let without_space = |(index, part): (usize, &'_ str)| {
        if index == 0 {
            part
        } else {
            part.strip_prefix(' ').unwrap_or(part)
        }
        .len()
    };
    let mut requirements: Vec<_> = parts
        .map(|(index, part)| &part[part.len() - without_space((index, part))..])
        .collect();
    while requirements.last().is_some_and(|last| last.is_empty()) {
        requirements.pop();
    }
    requirements.into_iter().map(str::trim).collect()
}

impl<'a> Cop<'a> for ValidGemVersionAnnotations {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for comment in &cx.comments {
            let Some(text) = comment.text().strip_prefix("# @version") else {
                continue;
            };
            let requirements = requirements(text);
            if requirements.is_empty() {
                cx.offense(*comment, "Invalid gem version(s) detected: empty version");
                return;
            }
            let invalid: Vec<_> = (requirements.into_iter())
                .filter(|requirement| !is_valid(requirement))
                .collect();
            if !invalid.is_empty() {
                let message = format!("Invalid gem version(s) detected: {}", invalid.join(", "));
                cx.offense(*comment, message);
            }
        }
    }
}
