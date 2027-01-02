use std::cell::LazyCell;

use biome_html_syntax::{HtmlOpeningElement, HtmlSelfClosingElement, HtmlSyntaxNode};
use biome_rowan::AstNode as _;

use crate::native::Found;

const TAGS: [(&str, &str); 7] = [
    ("{{", "}}"),
    ("{%", "%}"),
    ("{#", "#}"),
    ("<%", "%>"),
    ("<?", "?>"),
    ("${", "}"),
    ("{", "}"),
];

const BRANCHES: [&str; 17] = [
    "if",
    "elif",
    "elsif",
    "elseif",
    "else",
    "endif",
    "unless",
    "endunless",
    "for",
    "endfor",
    "empty",
    "with",
    "endwith",
    "set",
    "load",
    "end",
    "comment",
];

const BINDINGS: [&str; 12] = [
    ":",
    "v-bind:",
    "x-bind:",
    "bind:",
    "[attr.",
    "[",
    "data-ng-attr-",
    "ng-attr-",
    "data-ng-",
    "ng-",
    "data-th-",
    "th:",
];

pub(super) fn keep_what_is_certain(root: &HtmlSyntaxNode, text: &str, found: &mut Vec<Found>) {
    let tags = LazyCell::new(|| {
        let nodes = root.descendants();
        nodes
            .filter(|node| {
                HtmlOpeningElement::can_cast(node.kind())
                    || HtmlSelfClosingElement::can_cast(node.kind())
            })
            .map(|node| usize::from(node.text_trimmed_range().start()))
            .collect::<Vec<_>>()
    });
    let mut last: Option<(usize, Tag<'_>)> = None;
    found.retain(|found| {
        let problem = &found.problem;
        let place = text.get(problem.start..problem.end).unwrap_or_default();
        if !place.starts_with('<') {
            if found.rule.starts_with("useValid") && holds_template(place) {
                return false;
            }
            if !matches!(
                found.rule,
                "noDuplicateAttributes" | "noNoninteractiveTabindex"
            ) {
                return true;
            }
        }
        let is_tag = place.starts_with('<') && !place.starts_with("</");
        let start = if is_tag {
            Some(problem.start)
        } else {
            let after = tags.partition_point(|start| *start <= problem.start);
            after.checked_sub(1).and_then(|at| tags.get(at).copied())
        };
        let Some(start) = start else {
            return true;
        };
        if last.as_ref().is_none_or(|(at, _)| *at != start) {
            last = text.get(start..).map(|tag| (start, Tag::read(tag)));
        }
        last.as_ref()
            .is_none_or(|(_, tag)| is_certain(found.rule, tag))
    });
}

fn is_certain(rule: &str, tag: &Tag<'_>) -> bool {
    if rule == "noDuplicateAttributes" {
        return !tag.has_branches && !tag.has_more;
    }
    if tag.has_more {
        return false;
    }
    if rule == "useValidAriaRole" {
        let role = tag.attributes.iter().find(|(name, _)| *name == "role");
        return role.is_none_or(|(_, value)| !holds_template(value));
    }
    let needed: &[&str] = match rule {
        "useAltText" | "noSvgWithoutTitle" | "useAnchorContent" | "useHeadingContent" => {
            &["alt", "aria-label", "aria-labelledby", "title"]
        }
        "useButtonType" => &["type"],
        "useIframeTitle" => &["title"],
        "useIframeSandbox" => &["sandbox"],
        "useValidAnchor" => &["href"],
        "useHtmlLang" => &["lang"],
        "useMediaCaption" => &["muted"],
        "noSyncScripts" => &["async", "defer", "type"],
        "noLabelWithoutControl" => &["for"],
        "useFocusableInteractive" | "useAriaActivedescendantWithTabindex" => &["tabindex"],
        "useAriaPropsForRole" => &["aria-"],
        _ => return true,
    };
    let bound = |name: &str| {
        let name = BINDINGS.iter().find_map(|start| name.strip_prefix(start))?;
        Some(name.trim_end_matches(']').to_ascii_lowercase())
    };
    !tag.attributes.iter().any(|(name, _)| {
        let bound = bound(name);
        bound.is_some_and(|name| needed.iter().any(|needed| name.starts_with(needed)))
    })
}

fn holds_template(text: &str) -> bool {
    let tags = TAGS.iter().filter(|(open, _)| open.len() == 2);
    tags.into_iter().any(|(open, _)| text.contains(open))
}

#[derive(Default)]
struct Tag<'a> {
    attributes: Vec<(&'a str, &'a str)>,
    has_branches: bool,
    has_more: bool,
}

impl<'a> Tag<'a> {
    fn read(text: &'a str) -> Self {
        let mut tag = Self::default();
        let name = |c: char| c.is_whitespace() || matches!(c, '>' | '/' | '{' | '$');
        let mut at = 1 + text.get(1..).and_then(|rest| rest.find(name)).unwrap_or(0);
        while let Some(next) = text.get(at..).and_then(|rest| rest.chars().next()) {
            let rest = &text[at..];
            if let Some(length) = template_at(rest) {
                tag.add_template(&rest[..length]);
                at += length;
            } else if next == '>' {
                return tag;
            } else if next.is_whitespace() || matches!(next, '/' | '=' | '"' | '\'') {
                at += next.len_utf8();
            } else {
                at += tag.add_attribute(rest);
            }
        }
        tag.has_more = true;
        tag
    }

    fn add_template(&mut self, template: &str) {
        let inside = template.trim_start_matches(['{', '%', '<', '?', '-', '~']);
        let inside = inside.trim_start().trim_start_matches("php").trim_start();
        let end = inside.find(|c: char| !c.is_alphanumeric());
        let word = &inside[..end.unwrap_or(inside.len())];
        let is_branch = !template.starts_with("{{") && BRANCHES.contains(&word);
        if is_branch || template.starts_with("{#") {
            self.has_branches = true;
        } else {
            self.has_more = true;
        }
    }

    fn add_attribute(&mut self, text: &'a str) -> usize {
        let is_end = |c: char| c.is_whitespace() || matches!(c, '>' | '/' | '=' | '"' | '\'');
        let end = text.find(is_end).unwrap_or(text.len());
        let name = &text[..end];
        self.has_more |= name == "v-bind" || holds_template(name);
        let rest = text[end..].trim_start();
        let Some(rest) = rest.strip_prefix('=').map(str::trim_start) else {
            self.attributes.push((name, ""));
            return end;
        };
        let start = text.len() - rest.len();
        let length = match rest.chars().next() {
            Some(quote @ ('"' | '\'')) => self.length_in_quotes(rest, quote),
            _ => length_without_quotes(rest),
        };
        self.attributes.push((name, &rest[..length]));
        start + length
    }

    fn length_in_quotes(&mut self, text: &str, quote: char) -> usize {
        let mut at = 1;
        while let Some(next) = text.get(at..).and_then(|rest| rest.chars().next()) {
            let template = template_at(&text[at..]).filter(|_| !text[at..].starts_with("{\""));
            if next == quote {
                return at + 1;
            }
            match template {
                Some(length) if text[at..at + length].contains(quote) => {
                    self.has_more = true;
                    at += length;
                }
                _ => at += next.len_utf8(),
            }
        }
        text.len()
    }
}

fn length_without_quotes(text: &str) -> usize {
    let mut at = 0;
    while let Some(next) = text.get(at..).and_then(|rest| rest.chars().next()) {
        if let Some(length) = template_at(&text[at..]) {
            at += length;
        } else if next.is_whitespace() || next == '>' {
            break;
        } else {
            at += next.len_utf8();
        }
    }
    at
}

fn template_at(text: &str) -> Option<usize> {
    let (open, close) = TAGS.iter().find(|(open, _)| text.starts_with(open))?;
    let rest = text.get(open.len()..)?;
    let end = rest.find(close);
    Some(end.map_or(text.len(), |end| open.len() + end + close.len()))
}
