use crate::config::similar::{corrections, levenshtein};
use crate::config::{Unsupported, is_known_cop};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::names;
use crate::directive::{Directive, Occurrence};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(CopDirectiveSyntax),
    ..CopDef::new("Lint/CopDirectiveSyntax")
};

const MODES: &[&str] = &[
    "disable",
    "enable",
    "todo",
    "push",
    "pop",
    "disable-next",
    "todo-next",
    "enable-next",
    "next",
];

crate::regexes! {
    NEAR_MISS = r"\A\#+\s*([A-Za-z][\w-]*)\s*:\s*(?:disable-next|enable-next|todo-next|disable|enable|todo|push|next|pop)\b";
}

struct CopDirectiveSyntax;

fn malformed(problem: &str) -> String {
    format!("Malformed directive comment detected. {problem}")
}

fn problem(directive: &Directive<'_>) -> &'static str {
    match directive.after_marker().split_whitespace().next() {
        None => "The mode name is missing.",
        Some(mode) if !MODES.contains(&mode) => {
            "The mode name must be one of `enable`, `disable`, `disable-next`, `enable-next`, \
             `todo`, `todo-next`, `next`, `push`, or `pop`."
        }
        _ if directive.is_missing_cop_name() => "The cop name is missing.",
        _ if directive.has_invalid_signed_args() => {
            "`push` and `next` arguments must be `+`- or `-`-prefixed cop names, and `pop` takes \
             no arguments."
        }
        _ => {
            "Cop names must be separated by commas. Comment in the directive must start with `--`."
        }
    }
}

fn near_miss_keyword(text: &str) -> Option<&str> {
    let keyword = NEAR_MISS.captures(text)?.get(1)?.as_str();
    let letters: Vec<char> = keyword.to_lowercase().chars().collect();
    let rubocop: Vec<char> = "rubocop".chars().collect();
    (keyword != "rubocop" && levenshtein(&letters, &rubocop) <= 2).then_some(keyword)
}

fn merged(text: &str, occurrences: &[Occurrence<'_>]) -> Option<String> {
    let first = occurrences.first()?;
    let nexts = occurrences.iter().skip(1).map(|next| next.begin);
    let is_adjacent = occurrences
        .iter()
        .zip(nexts.chain([text.len()]))
        .all(|(occurrence, next)| text[occurrence.end..next].trim().is_empty());
    let is_same_mode = occurrences.iter().all(|o| o.mode == first.mode)
        || occurrences
            .iter()
            .all(|o| matches!(o.mode, "disable" | "todo"));
    let mut cops: Vec<&str> = Vec::new();
    for cop in occurrences.iter().flat_map(|o| o.cops.split(',')) {
        let cop = cop.trim();
        if !cop.is_empty() && !cops.contains(&cop) {
            cops.push(cop);
        }
    }
    let is_mergeable = is_adjacent && is_same_mode && !cops.is_empty() && !cops.contains(&"all");
    is_mergeable.then(|| format!("# rubocop:{} {}", first.mode, cops.join(", ")))
}

fn unknown_cop_name<'a>(cx: &Cx<'a>, directive: &Directive<'a>) -> Option<&'a str> {
    if directive.is_pop() || directive.is_all_cops() {
        return None;
    }
    let names = if directive.is_push() || directive.is_next() {
        let mut args = directive.signed_args();
        let first = args.first().map(|arg| arg.0);
        args.sort_by_key(|arg| Some(arg.0) != first);
        args.into_iter().map(|(_, name)| name).collect()
    } else {
        directive.raw_cop_names()
    };
    names.into_iter().find(|name| {
        let is_known = is_known_cop(name).unwrap_or_else(|_| {
            cx.abort();
            false
        });
        !is_known && !may_be_provided(cx, name)
    })
}

fn unknown_cop_message(name: &str) -> String {
    let suggestion = corrections(name, names())
        .first()
        .map_or_else(String::new, |similar| {
            format!(" (did you mean `{similar}`?)")
        });
    format!("Unknown cop name `{name}`{suggestion}.")
}

const EXTENSIONS: &[(&str, &[&str])] = &[
    ("rubocop-capybara", &["Capybara"]),
    ("rubocop-factory_bot", &["FactoryBot"]),
    ("rubocop-minitest", &["Minitest"]),
    ("rubocop-packaging", &["Packaging"]),
    ("rubocop-performance", &["Performance"]),
    ("rubocop-rails", &["Rails"]),
    ("rubocop-rake", &["Rake"]),
    ("rubocop-rspec", &["RSpec"]),
    ("rubocop-rspec_rails", &["RSpecRails"]),
    ("rubocop-thread_safety", &["ThreadSafety"]),
];

pub(super) fn may_be_provided(cx: &Cx<'_>, name: &str) -> bool {
    cx.all.unsupported().iter().any(|item| match item {
        Unsupported::Cop(_) | Unsupported::Pattern { .. } => false,
        Unsupported::RequiredFile(_) | Unsupported::Erb { .. } | Unsupported::Remote(_) => true,
        Unsupported::Plugin(plugin) => {
            let known = EXTENSIONS.iter().find(|(extension, _)| extension == plugin);
            known.is_none_or(|(_, departments)| {
                name.split_once('/')
                    .is_none_or(|(department, _)| departments.contains(&department))
            })
        }
    })
}

fn check<'a>(cx: &Cx<'a>, directive: &Directive<'a>) {
    let comment = directive.comment;
    let occurrences = directive.occurrences();
    let is_next = directive.is_disable_next() || directive.is_enable_next() || directive.is_next();
    if occurrences.len() > 1 {
        let message = malformed(
            "Only the first directive on a line takes effect. List the cop names in a single \
             directive instead.",
        );
        cx.add(comment, message, |fix| {
            if let Some(text) = merged(comment.text(), &occurrences) {
                fix.replace(comment, text);
            }
        });
    } else if directive.is_malformed() {
        cx.offense(comment, malformed(problem(directive)));
    } else if is_next && !cx.is_comment_only_line(directive.line()) {
        cx.offense(
            comment,
            "A `-next` directive must be on its own line, above the statement it applies to.",
        );
    } else if let Some(name) = unknown_cop_name(cx, directive) {
        cx.offense(comment, unknown_cop_message(name));
    }
}

impl<'a> Cop<'a> for CopDirectiveSyntax {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for &comment in &cx.comments {
            let directive = Directive::new(comment);
            if directive.starts_with_marker() {
                check(cx, &directive);
            } else if let Some(keyword) = near_miss_keyword(comment.text()) {
                cx.offense(
                    comment,
                    malformed(&format!(
                        "The directive keyword must be `rubocop`, not `{keyword}`."
                    )),
                );
            }
        }
    }
}
