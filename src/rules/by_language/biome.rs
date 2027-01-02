use camino::Utf8Path;
use oxc_linter::loader::holds_template_tags;
use rasp_biome_rules::css::Place;
use rasp_biome_rules::native::Found as Theirs;
use rasp_biome_rules::{Change, Problem, css, html, json};
use serde_json::Value;

use super::{CSS_SYNTAX, Found, HTML_SYNTAX, JSON_SYNTAX, Outcome, Wanted};
use crate::diagnostic::{Finding, Fix};
use crate::rules::{FileCtx, Options};

type Result = std::result::Result<std::result::Result<Vec<Theirs>, Problem>, String>;

pub(super) fn css(ctx: &FileCtx<'_>, wanted: &[Wanted], options: &Options) -> Found {
    found(ctx, wanted, options, CSS_SYNTAX, |text, path, settings| {
        let rules = css::rules(path, settings.iter().map(|(name, own)| (*name, own)))?;
        Ok(css::problems(text, path, &rules))
    })
}

const READ_A_VALUE: [&str; 5] = [
    "useButtonType",
    "useValidAriaRole",
    "useValidAriaValues",
    "useValidAutocomplete",
    "useValidLang",
];

pub(super) fn html(ctx: &FileCtx<'_>, wanted: &[Wanted], options: &Options) -> Found {
    let is_template = holds_template_tags(ctx.text);
    found(ctx, wanted, options, HTML_SYNTAX, |text, path, settings| {
        let rules = html::rules(path, settings.iter().map(|(name, own)| (*name, own)))?;
        let mut problems = html::problems(text, path, &rules);
        match &mut problems {
            Ok(found) => {
                found.retain(|found| !is_template || !is_about_a_template_tag(text, found));
            }
            Err(unread) => unread.message.insert_str(0, why_unread(is_template)),
        }
        Ok(problems)
    })
}

const fn why_unread(is_template: bool) -> &'static str {
    if is_template {
        "a page with template tags such as `{{ }}` is not checked, because of invalid HTML: "
    } else {
        "this page is not checked, because it could not be read: "
    }
}

fn is_about_a_template_tag(text: &str, found: &Theirs) -> bool {
    let problem = &found.problem;
    READ_A_VALUE.contains(&found.rule)
        && text
            .get(problem.start..problem.end)
            .is_some_and(holds_template_tags)
        && (found.rule != "useButtonType" || problem.message.contains("valid type"))
}

pub(super) fn json(ctx: &FileCtx<'_>, wanted: &[Wanted], options: &Options) -> Found {
    let path = Utf8Path::from_path(&options.base)
        .unwrap_or_else(|| Utf8Path::new(""))
        .join(ctx.path);
    found(ctx, wanted, options, JSON_SYNTAX, |text, _, settings| {
        let rules = json::rules(&path, settings.iter().map(|(name, own)| (*name, own)))?;
        Ok(json::problems(text, &path, &rules))
    })
}

pub(super) fn styles(ctx: &FileCtx<'_>, wanted: &[Wanted], options: &Options) -> Found {
    if !may_hold_styles(ctx.text) {
        return Vec::new();
    }
    let (text, mark) = without_mark(ctx.text);
    let path = Utf8Path::new(ctx.path);
    let styles = match html::styles(text, path) {
        Ok(styles) => styles,
        Err(mut problem) => {
            let why = "the styles are not checked, because of invalid HTML: ";
            problem.message.insert_str(0, why);
            return vec![(Outcome::Unread(HTML_SYNTAX), finding(problem, mark))];
        }
    };
    let settings = settings(wanted, options);
    let rules = match css::rules(path, settings.iter().map(|(name, own)| (*name, own))) {
        Ok(rules) => rules,
        Err(why) => return told(Err(why), wanted, CSS_SYNTAX, mark),
    };
    let mut found = Vec::new();
    for (place, kind) in styles {
        let start = place.start + mark;
        let Some(css) = text.get(place.clone()) else {
            continue;
        };
        let is_written_as_text = kind == Place::Element || css.contains("<![CDATA[");
        let of_xml: &[&str] = if kind == Place::Drawing {
            &["&lt;", "&gt;", "&amp;"]
        } else {
            &[]
        };
        let mut references = ["&quot;", "&apos;", "&#"].iter().chain(of_xml);
        if !is_written_as_text && references.any(|reference| css.contains(reference)) {
            let message = "a style with character references such as `&quot;` is not checked";
            let finding = Finding::new(start, place.end + mark, message.to_owned());
            found.push((Outcome::Unchecked(CSS_SYNTAX), finding));
        } else if holds_template_tags(css) {
            let message = "a style with template tags such as `{{ }}` is not checked";
            let finding = Finding::new(start, place.end + mark, message.to_owned());
            found.push((Outcome::Unchecked(CSS_SYNTAX), finding));
        } else {
            let mut problems = css::problems_in_page(css, kind, &rules);
            for one in problems.iter_mut().flatten() {
                let fix = one.problem.fix.take();
                one.problem.fix = fix.filter(|fix| !ends_the_style(css, fix));
            }
            found.extend(told(Ok(problems), wanted, CSS_SYNTAX, start));
        }
    }
    found
}

fn ends_the_style(css: &str, fix: &Change) -> bool {
    const ENDS: [&str; 2] = ["</style", "]]>"];
    let before = css.get(css.floor_char_boundary(fix.start.saturating_sub(6))..fix.start);
    let after = css.get(fix.end..css.ceil_char_boundary(fix.end + 6));
    let text = [before, Some(fix.text.as_str()), after].map(Option::unwrap_or_default);
    let text = text.concat().to_ascii_lowercase();
    ENDS.iter().any(|end| text.contains(end))
}

fn may_hold_styles(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let is_set = |rest: &str| rest.trim_start().starts_with('=');
    lower.contains("<style") || lower.split("style").skip(1).any(is_set)
}

fn without_mark(text: &str) -> (&str, usize) {
    let bare = text.strip_prefix('\u{feff}').unwrap_or(text);
    (bare, text.len() - bare.len())
}

fn settings<'w>(wanted: &'w [Wanted], options: &Options) -> Vec<(&'w str, Value)> {
    wanted
        .iter()
        .map(|(id, name)| (*name, as_in_biome(options.by_language.get(id))))
        .collect()
}

fn found(
    ctx: &FileCtx<'_>,
    wanted: &[Wanted],
    options: &Options,
    syntax: &'static str,
    problems: impl FnOnce(&str, &Utf8Path, &[(&str, Value)]) -> Result,
) -> Found {
    let (text, mark) = without_mark(ctx.text);
    let settings = settings(wanted, options);
    let problems = problems(text, Utf8Path::new(ctx.path), &settings);
    told(problems, wanted, syntax, mark)
}

fn told(problems: Result, wanted: &[Wanted], syntax: &'static str, offset: usize) -> Found {
    let id_of = |rule: &str| wanted.iter().find(|(_, name)| *name == rule);
    let why = match syntax {
        HTML_SYNTAX => "",
        JSON_SYNTAX => "invalid JSON: ",
        _ => "invalid CSS: ",
    };
    match problems {
        Ok(Ok(found)) => found
            .into_iter()
            .filter_map(|found| {
                let (id, _) = id_of(found.rule)?;
                Some((Outcome::Problem(id), finding(found.problem, offset)))
            })
            .collect(),
        Ok(Err(mut unread)) => {
            unread.message.insert_str(0, why);
            vec![(Outcome::Unread(syntax), finding(unread, offset))]
        }
        Err(why) => vec![(Outcome::Unread(syntax), Finding::new(offset, offset, why))],
    }
}

fn as_in_biome(options: Option<&toml::Table>) -> Value {
    let options = options.into_iter().flatten();
    options
        .filter_map(|(key, value)| Some((camel_case(key), serde_json::to_value(value).ok()?)))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

fn camel_case(key: &str) -> String {
    let mut words = key.split('_');
    let mut name = words.next().unwrap_or_default().to_owned();
    for word in words {
        let mut letters = word.chars();
        name.extend(letters.next().map(|first| first.to_ascii_uppercase()));
        name.push_str(letters.as_str());
    }
    name
}

fn finding(problem: Problem, mark: usize) -> Finding {
    let mut finding = Finding::new(problem.start + mark, problem.end + mark, problem.message);
    finding.fix = problem.fix.map(|change| Fix {
        start: change.start + mark,
        end: change.end + mark,
        replacement: change.text,
    });
    finding
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repairs_in_css_are_found_in_a_straight_line() {
        let text = |count: usize| {
            let rule = ".tea::before {\n  content: \"\\g\" \"\\é\";\n}\n";
            (count, rule.repeat(count))
        };
        let name = "noUselessEscapeInString";
        let path = Utf8Path::new("a.css");
        let rules = css::rules(path, [(name, &serde_json::json!({}))]).unwrap();
        crate::growth::in_a_straight_line("rules", 4_000, text, |(count, text)| {
            let found = css::problems(text, path, &rules).unwrap();
            assert_eq!(found.len(), count * 2);
            let last = found.last().unwrap().problem.fix.as_ref().unwrap();
            let mut fixed = text.to_owned();
            fixed.replace_range(last.start..last.end, &last.text);
            assert!(fixed.ends_with("content: \"\\g\" \"é\";\n}\n"), "{last:?}");
        });
    }
}
