use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::directive::Directive;
use crate::file::Comment;
use crate::rewriter::Corrector;
use crate::ruby_regex::Regexp;
use crate::source::RubyStr;
use crate::util::split;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |cx| {
        Box::new(DisableCopsWithinSourceCodeDirective {
            allowed_directives: cx.config.strings("AllowedDirectives"),
            allowed: cx.config.strings("AllowedCops"),
            disallowed: cx.config.strings("DisallowedCops"),
            is_allowed_with_reason: match cx.config.get("AllowTrailingComment") {
                Some(value) if *value != Value::Nil => value.truthy(),
                _ => cx.config.truthy("AllowWithReason"),
            },
        })
    },
    ..CopDef::new("Style/DisableCopsWithinSourceCodeDirective")
};

struct DisableCopsWithinSourceCodeDirective {
    allowed_directives: Vec<String>,
    allowed: Vec<String>,
    disallowed: Vec<String>,
    is_allowed_with_reason: bool,
}

crate::regexes! {
    TRAILING_COMMA = r",\s*$";
}

fn has_signed_args(directive: &Directive<'_>) -> bool {
    directive.is_push() || directive.is_next()
}

fn directive_cops<'a>(directive: &Directive<'a>) -> Vec<&'a str> {
    if !has_signed_args(directive) {
        return directive.cops.map_or_else(Vec::new, |cops| {
            split(cops, ",")
                .into_iter()
                .map(RubyStr::strip_ws)
                .collect()
        });
    }
    let args = directive.signed_args();
    let first = args.first().map(|(sign, _)| *sign);
    let (same, other): (Vec<_>, Vec<_>) = args.iter().partition(|(sign, _)| Some(*sign) == first);
    same.into_iter()
        .chain(other)
        .map(|(_, name)| name)
        .collect()
}

fn is_listed(names: &[String], cop: &str) -> bool {
    let department = cop.split('/').next();
    names
        .iter()
        .any(|name| name == cop || Some(name.as_str()) == department)
}

fn matching_pop<'a>(cx: &Cx<'a>, push: Comment<'a>) -> Option<Comment<'a>> {
    let mut pushes = Vec::new();
    for directive in &cx.comment_config.directives {
        if directive.is_push() {
            pushes.push(directive.comment);
        } else if directive.is_pop() && pushes.pop().is_some_and(|p| p.range == push.range) {
            return Some(directive.comment);
        }
    }
    None
}

fn without_first(text: &str, regexp: &Regexp) -> String {
    regexp.find(text).map_or_else(
        || text.to_owned(),
        |found| format!("{}{}", &text[..found.start()], &text[found.end()..]),
    )
}

fn remove_cops<'a>(fix: &mut Corrector<'a>, directive: &Directive<'a>, cops: &[&str]) {
    let names: Vec<_> = cops.iter().map(|cop| fancy_regex::escape(cop)).collect();
    let names = names.join("|");
    if has_signed_args(directive) {
        let regexp = Regexp::new(&format!(r"\s+[+-](?:{names})(?!\S)"), "");
        let range = directive.range();
        fix.replace(range, regexp.replace_all(range.source(), |_| String::new()));
    } else {
        let regexp = Regexp::new(&format!(r"(?:{names}),?\s*"), "");
        let text = without_first(directive.comment.text(), &regexp);
        fix.replace(directive.comment, without_first(&text, &TRAILING_COMMA));
    }
}

impl DisableCopsWithinSourceCodeDirective {
    fn is_ignored(&self, directive: &Directive<'_>) -> bool {
        let is_exempt = directive.mode.is_some_and(|mode| {
            self.allowed_directives
                .iter()
                .any(|name| name == mode.name())
        });
        is_exempt
            || (self.is_allowed_with_reason
                && (directive.reason().is_some() || directive.is_enabled()))
    }

    fn disallowed<'a>(&self, cops: &[&'a str]) -> Vec<&'a str> {
        if self.disallowed.is_empty() {
            return cops
                .iter()
                .copied()
                .filter(|cop| *cop == "all" || !is_listed(&self.allowed, cop))
                .collect();
        }
        if cops.contains(&"all") {
            return cops.to_vec();
        }
        let mut found = Vec::new();
        for cop in cops {
            if is_listed(&self.disallowed, cop) && !found.contains(cop) {
                found.push(*cop);
            }
        }
        found
    }

    fn message(&self, cops: &[&str]) -> String {
        if self.is_allowed_with_reason {
            "RuboCop disable directives without a `--` justification comment are not permitted."
                .to_owned()
        } else if self.allowed.is_empty() && self.disallowed.is_empty() {
            "RuboCop disable/enable directives are not permitted.".to_owned()
        } else {
            format!(
                "RuboCop disable/enable directives for `{}` are not permitted.",
                cops.join("`, `")
            )
        }
    }
}

impl<'a> Cop<'a> for DisableCopsWithinSourceCodeDirective {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for directive in &cx.comment_config.directives {
            if self.is_ignored(directive) {
                continue;
            }
            let cops = directive_cops(directive);
            let disallowed = self.disallowed(&cops);
            if disallowed.is_empty() {
                continue;
            }
            cx.add(directive.comment, self.message(&disallowed), |fix| {
                if self.is_allowed_with_reason {
                    return;
                }
                if cops.len() != disallowed.len() {
                    remove_cops(fix, directive, &disallowed);
                    return;
                }
                fix.replace(directive.comment, "");
                let pop = directive.is_push().then_some(directive.comment);
                if let Some(pop) = pop.and_then(|push| matching_pop(cx, push)) {
                    fix.replace(pop, "");
                }
            });
        }
    }
}
