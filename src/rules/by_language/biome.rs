use camino::Utf8Path;
use oxc_linter::loader::holds_template_tags;
use rasp_biome_rules::css::Place;
use rasp_biome_rules::native::Found as Theirs;
use rasp_biome_rules::{Problem, css, html, json};
use serde_json::Value;

use super::{Found, Outcome, Wanted};
use crate::diagnostic::{Finding, Fix};
use crate::rules::{FileCtx, Options};

type Result = std::result::Result<std::result::Result<Vec<Theirs>, Problem>, String>;

pub(super) fn css(ctx: &FileCtx<'_>, wanted: &[Wanted], options: &Options) -> Found {
    found(ctx, wanted, options, "CSS", |text, path, settings| {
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
    found(ctx, wanted, options, "HTML", |text, path, settings| {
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
    found(ctx, wanted, options, "JSON", |text, _, settings| {
        let rules = json::rules(&path, settings.iter().map(|(name, own)| (*name, own)))?;
        Ok(json::problems(text, &path, &rules))
    })
}

pub(super) fn styles(ctx: &FileCtx<'_>, wanted: &[Wanted], options: &Options) -> Found {
    let Some((first, _)) = wanted.first() else {
        return Vec::new();
    };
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
            return vec![(*first, Outcome::Unchecked, finding(problem, mark))];
        }
    };
    let settings = settings(wanted, options);
    let rules = match css::rules(path, settings.iter().map(|(name, own)| (*name, own))) {
        Ok(rules) => rules,
        Err(why) => return told(Err(why), wanted, "CSS", mark),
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
            found.push((*first, Outcome::Unchecked, finding));
        } else if holds_template_tags(css) {
            let message = "a style with template tags such as `{{ }}` is not checked";
            let finding = Finding::new(start, place.end + mark, message.to_owned());
            found.push((*first, Outcome::Unchecked, finding));
        } else {
            let problems = css::problems_in_page(css, kind, &rules);
            found.extend(told(Ok(problems), wanted, "CSS", start));
        }
    }
    found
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
    language: &str,
    problems: impl FnOnce(&str, &Utf8Path, &[(&str, Value)]) -> Result,
) -> Found {
    if wanted.is_empty() {
        return Vec::new();
    }
    let (text, mark) = without_mark(ctx.text);
    let settings = settings(wanted, options);
    let problems = problems(text, Utf8Path::new(ctx.path), &settings);
    told(problems, wanted, language, mark)
}

fn told(problems: Result, wanted: &[Wanted], language: &str, offset: usize) -> Found {
    let Some((first, _)) = wanted.first() else {
        return Vec::new();
    };
    let id_of = |rule: &str| wanted.iter().find(|(_, name)| *name == rule);
    let whole = |finding| vec![(*first, Outcome::Problem, finding)];
    match problems {
        Ok(Ok(found)) => found
            .into_iter()
            .filter_map(|found| {
                let (id, _) = id_of(found.rule)?;
                Some((*id, Outcome::Problem, finding(found.problem, offset)))
            })
            .collect(),
        Ok(Err(unread)) if language == "HTML" => {
            vec![(*first, Outcome::Unchecked, finding(unread, offset))]
        }
        Ok(Err(mut unread)) => {
            unread
                .message
                .insert_str(0, &format!("invalid {language}: "));
            whole(finding(unread, offset))
        }
        Err(why) => whole(Finding::new(offset, offset, why)),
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
