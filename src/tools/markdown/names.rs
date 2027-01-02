use std::cmp::Reverse;
use std::collections::BTreeMap;

use regex::Regex;

use super::lines::{Area, Position};
use super::options::ProperNames;
use super::page::{Page, units};
use super::rules::Out;
use super::tokens::{Kind, Token, Tree};

fn read_tokens<'t>(page: &'t Page<'_>, options: &ProperNames) -> Vec<&'t Token> {
    let mut hidden = 0;
    let mut tokens = Vec::new();
    for (id, token) in page.tree.all() {
        if id < hidden {
            continue;
        }
        let is_read = match token.kind {
            Kind::Data => true,
            Kind::CodeFlowValue | Kind::CodeTextData => options.code_blocks,
            Kind::HtmlFlowData | Kind::HtmlTextData => options.html_elements,
            Kind::CodeFencedFence | Kind::Definition | Kind::Reference | Kind::Resource => {
                hidden = page.tree.after(id);
                false
            }
            _ => false,
        };
        if is_read {
            tokens.push(token);
        }
    }
    tokens
}

fn pattern(name: &str) -> Option<Regex> {
    let is_word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    let start = if is_word(name.chars().next()) {
        r"(?-u:\b)_*"
    } else {
        ""
    };
    let end = if is_word(name.chars().next_back()) {
        r"_*(?-u:\b)"
    } else {
        ""
    };
    let name = regex::escape(name);
    Regex::new(&format!("(?i){start}({name}){end}")).ok()
}

#[derive(Default)]
struct Known(BTreeMap<Position, Position>);

impl Known {
    fn meeting(&self, area: Area) -> Option<Area> {
        let (&start, &end) = self.0.range(..=area.end).next_back()?;
        (end >= area.start).then_some(Area { start, end })
    }

    fn meets(&self, area: Area) -> bool {
        self.meeting(area).is_some()
    }

    fn add(&mut self, mut area: Area) {
        while let Some(other) = self.meeting(area) {
            _ = self.0.remove(&other.start);
            area.start = area.start.min(other.start);
            area.end = area.end.max(other.end);
        }
        _ = self.0.insert(area.start, area.end);
    }
}

impl Extend<Area> for Known {
    fn extend<T: IntoIterator<Item = Area>>(&mut self, areas: T) {
        for area in areas {
            self.add(area);
        }
    }
}

fn links(page: &Page<'_>, token: &Token) -> Vec<Area> {
    let text = page.tree.text(token);
    let after = page.end_column(token);
    Tree::parse(text, &[0])
        .of(&[Kind::LiteralAutolink])
        .map(|(_, link)| Area {
            start: (
                token.start_line,
                page.column(token).saturating_add(link.start),
            ),
            end: (token.start_line, after.saturating_add(link.end)),
        })
        .collect()
}

pub(super) fn md044(page: &Page<'_>, options: &ProperNames, out: &mut Out<'_>) {
    if options.names.is_empty() {
        return;
    }
    let mut names: Vec<&str> = options.names.iter().map(String::as_str).collect();
    names.sort_by_key(|name| (Reverse(units(name)), name.to_lowercase()));
    let tokens = read_tokens(page, options);
    let mut is_scanned = vec![false; tokens.len()];
    let mut known = Known::default();
    for name in &names {
        let Some(pattern) = pattern(name) else {
            continue;
        };
        for (token, is_scanned) in tokens.iter().zip(&mut is_scanned) {
            for found in pattern.captures_iter(page.tree.text(token)) {
                let Some(found) = found.get(1) else {
                    continue;
                };
                let start = page.column(token).saturating_add(found.start());
                let area = Area::in_line(token.start_line, start, found.len());
                if !names.contains(&found.as_str()) && !known.meets(area) {
                    if !*is_scanned {
                        *is_scanned = true;
                        known.extend(links(page, token));
                    }
                    if !known.meets(area) {
                        out.span(
                            token.start_line,
                            start..start.saturating_add(found.len()),
                            format!("expected `{name}`, found `{}`", found.as_str()),
                        );
                    }
                }
                known.add(area);
            }
        }
    }
}
