pub(crate) mod by_language;
mod private_key;
mod repeated;

use std::borrow::Cow;
use std::cell::{Cell, LazyCell, OnceCell};
use std::collections::BTreeMap;
use std::collections::hash_map::Entry;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, OnceLock};

use aho_corasick::{AhoCorasick, AhoCorasickKind, MatchKind};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonc_parser::ast::Value as JsonValue;
use jsonc_parser::common::Ranged as _;
use jsonc_parser::errors::ParseErrorKind;
use jsonc_parser::{CollectOptions, ParseOptions};
use regex::{Match, Regex};
use rustc_hash::FxHashMap;

use crate::comments::{self, Comment, Lexed};
use crate::config::{Config, Preset, RuleSetting};
use crate::diagnostic::{Finding, Severity};
use crate::glance::Glance;
use crate::keep::{self, Literals};
use crate::kept_spaces::{
    self, Place, Places, Script, Spaces, has_extension, keeps_blank_lines, keeps_missing_newline,
    reads_crlf_as_lf,
};
use crate::lang::Lang;

const JSON_NOTE: &str = "//";

#[derive(Debug)]
pub(crate) struct FileCtx<'a> {
    pub(crate) path: &'a str,
    pub(crate) text: &'a str,
    pub(crate) lang: Lang,
    pub(crate) glance: Glance,
    lexed: OnceCell<Arc<Lexed>>,
    parsed: OnceCell<Option<Script>>,
    beside_markup: OnceCell<Option<Vec<Comment>>>,
    reads_comments: OnceCell<bool>,
    last_comment: Cell<(Option<usize>, bool)>,
    places: OnceCell<Places<'a>>,
    literals: OnceCell<Literals>,
    yaml_values: OnceCell<Vec<std::ops::Range<usize>>>,
    is_clean_json: OnceCell<bool>,
}

impl<'a> FileCtx<'a> {
    pub(crate) fn new(path: &'a str, text: &'a str, lang: Lang) -> Self {
        Self {
            path,
            text,
            lang,
            glance: Glance::of(text),
            lexed: OnceCell::new(),
            parsed: OnceCell::new(),
            beside_markup: OnceCell::new(),
            reads_comments: OnceCell::new(),
            last_comment: Cell::new((None, false)),
            places: OnceCell::new(),
            literals: OnceCell::new(),
            yaml_values: OnceCell::new(),
            is_clean_json: OnceCell::new(),
        }
    }

    fn is_clean_json(&self) -> bool {
        *self
            .is_clean_json
            .get_or_init(|| repeated::has_none(without_mark(self.text)))
    }

    pub(crate) fn lexed(&self) -> &Arc<Lexed> {
        self.lexed.get_or_init(|| {
            crate::quoting::fish(self.path, self.text)
                .unwrap_or_else(|| comments::lex(self.text, self.lang))
                .into()
        })
    }

    pub(crate) fn parsed(&self) -> Option<&Script> {
        self.parsed
            .get_or_init(|| kept_spaces::parsed(self))
            .as_ref()
    }

    pub(crate) fn comments_beside_markup(&self) -> Option<&[Comment]> {
        self.beside_markup
            .get_or_init(|| comments::every::beside_markup(self))
            .as_deref()
    }

    pub(crate) fn places(&self) -> &Places<'a> {
        self.places.get_or_init(|| Places::new(self))
    }

    pub(crate) fn place(&self, at: usize) -> Place {
        if has_extension(self.path, ELIXIR) && self.places().is_unknown(at) {
            return self
                .elixir_comment(at)
                .map_or_else(|| keep::Places::new(self).at(at), |_| Place::Comment);
        }
        let place = self.places().at(at);
        let is_sure = place == Place::Comment || self.is_read_exactly(at);
        if place != Place::Value && !is_sure && keep::Places::new(self).at(at) == Place::Value {
            Place::Value
        } else {
            place
        }
    }

    fn comment(&self, at: usize) -> Option<Cow<'_, Comment>> {
        self.places()
            .comment(at)
            .map(Cow::Borrowed)
            .or_else(|| self.elixir_comment(at).map(Cow::Owned))
    }

    fn elixir_comment(&self, at: usize) -> Option<Comment> {
        if !has_extension(self.path, ELIXIR) || self.literals().holds(at) {
            return None;
        }
        let begin = self
            .text
            .get(..at)?
            .rfind('\n')
            .map_or(0, |newline| newline + 1);
        let line = self.text.get(begin..)?.lines().next()?;
        let body = line.trim_start();
        body.starts_with('#').then(|| Comment {
            start: begin + line.len() - body.len(),
            end: begin + line.len(),
            body: body.trim_end().to_owned(),
        })
    }

    fn is_read_by_literals_alone(&self, at: usize) -> bool {
        self.lang == Lang::Text
            && self.places().is_unknown(at)
            && (has_extension(self.path, ELIXIR) || self.literals().is_of_a_page())
    }

    fn is_read_exactly(&self, at: usize) -> bool {
        let has_mixed_text = self.lang.is_js_family()
            || matches!(
                self.lang,
                Lang::CSharp | Lang::Html | Lang::Vue | Lang::Svelte | Lang::Astro
            );
        !has_mixed_text && !self.places().is_unknown(at) && self.literals().is_of_a_known_language()
    }

    pub(crate) fn yaml_values(&self) -> &[std::ops::Range<usize>] {
        self.yaml_values.get_or_init(|| {
            if self.lang == Lang::Yaml {
                keep::yaml_values(self.text)
            } else {
                Vec::new()
            }
        })
    }

    pub(crate) fn literals(&self) -> &Literals {
        self.literals.get_or_init(|| {
            Literals::with(self.path, self.text, |lang| {
                if lang == self.lang {
                    self.lexed().strings.clone()
                } else {
                    comments::lex(self.text, lang).strings
                }
            })
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Meta {
    pub(crate) id: &'static str,
    pub(crate) summary: &'static str,
    pub(crate) recommended: Severity,
    pub(crate) strict: Severity,
    pub(crate) fixable: bool,
}

impl Meta {
    pub(crate) fn suppression(&self) -> String {
        if matches!(self.id, "max-file-size" | "lockfile-conflict") {
            "A comment cannot suppress this rule. Turn it off for some paths with [[overrides]]."
                .to_owned()
        } else {
            format!(
                "Suppress one line with a `rasp-ignore {}` comment.",
                self.id
            )
        }
    }
}

const fn copied(id: &'static str, summary: &'static str, fixable: bool) -> Meta {
    Meta {
        id,
        summary,
        recommended: Severity::Off,
        strict: Severity::Off,
        fixable,
    }
}

const fn strict(id: &'static str, summary: &'static str, fixable: bool) -> Meta {
    Meta {
        strict: Severity::Error,
        ..copied(id, summary, fixable)
    }
}

const fn strict_warning(id: &'static str, summary: &'static str, fixable: bool) -> Meta {
    Meta {
        strict: Severity::Warn,
        ..copied(id, summary, fixable)
    }
}

pub(crate) const CATALOG: &[Meta] = &[
    Meta {
        id: "no-em-dash",
        summary: "Forbids the em-dash character (U+2014) in code, docs and strings",
        recommended: Severity::Warn,
        strict: Severity::Error,
        fixable: true,
    },
    Meta {
        id: "no-comments",
        summary: "Forbids code comments in every language, except machine-read directives and license blocks",
        recommended: Severity::Off,
        strict: Severity::Error,
        fixable: false,
    },
    Meta {
        id: "secrets",
        summary: "Finds committed API keys, tokens and private keys",
        recommended: Severity::Error,
        strict: Severity::Error,
        fixable: false,
    },
    Meta {
        id: "conflict-markers",
        summary: "Finds leftover git merge conflict markers",
        recommended: Severity::Error,
        strict: Severity::Error,
        fixable: false,
    },
    Meta {
        id: "invisible-unicode",
        summary: "Finds bidi control and zero-width characters (Trojan Source)",
        recommended: Severity::Error,
        strict: Severity::Error,
        fixable: true,
    },
    Meta {
        id: "debug-leftovers",
        summary: "Finds console.log, debugger, dbg!, breakpoint() and pdb leftovers",
        recommended: Severity::Warn,
        strict: Severity::Error,
        fixable: false,
    },
    Meta {
        id: "trailing-whitespace",
        summary: "Finds spaces and tabs at the end of lines",
        recommended: Severity::Warn,
        strict: Severity::Error,
        fixable: true,
    },
    Meta {
        id: "final-newline",
        summary: "Requires text files to end with exactly one newline",
        recommended: Severity::Warn,
        strict: Severity::Error,
        fixable: true,
    },
    Meta {
        id: "no-crlf",
        summary: "Forbids Windows CRLF line endings",
        recommended: Severity::Off,
        strict: Severity::Error,
        fixable: true,
    },
    Meta {
        id: "max-lines",
        summary: "Keeps files under a line budget (option: max, default 800)",
        recommended: Severity::Off,
        strict: Severity::Warn,
        fixable: false,
    },
    Meta {
        id: "max-file-size",
        summary: "Keeps text files under a byte budget (option: max_bytes, default 1 MiB)",
        recommended: Severity::Warn,
        strict: Severity::Error,
        fixable: false,
    },
    Meta {
        id: "json-syntax",
        summary: "Reports JSON files that do not parse",
        recommended: Severity::Error,
        strict: Severity::Error,
        fixable: false,
    },
    Meta {
        id: "json-duplicate-keys",
        summary: "Reports a key that stands twice in one object of a JSON file",
        recommended: Severity::Error,
        strict: Severity::Error,
        fixable: false,
    },
    Meta {
        id: "toml-syntax",
        summary: "Reports TOML files that do not parse",
        recommended: Severity::Error,
        strict: Severity::Error,
        fixable: false,
    },
    Meta {
        id: "lockfile-conflict",
        summary: "Reports directories with lockfiles from more than one package manager",
        recommended: Severity::Error,
        strict: Severity::Error,
        fixable: false,
    },
    Meta {
        id: "todo-comments",
        summary: "Finds TODO, FIXME, XXX and HACK markers",
        recommended: Severity::Off,
        strict: Severity::Warn,
        fixable: false,
    },
    Meta {
        id: "no-smart-quotes",
        summary: "Forbids curly quotes in code files",
        recommended: Severity::Off,
        strict: Severity::Warn,
        fixable: true,
    },
    copied(
        "css-baseline",
        "Finds CSS that not every current browser supports",
        false,
    ),
    strict_warning(
        "css-deprecated-media-type",
        "Finds media types that are no longer in use",
        false,
    ),
    strict_warning(
        "css-descending-specificity",
        "Finds a weaker selector after a stronger one for the same element",
        false,
    ),
    strict(
        "css-duplicate-at-import-rules",
        "Finds the same `@import` twice",
        false,
    ),
    strict(
        "css-duplicate-custom-properties",
        "Finds a custom property that is set twice in one block",
        false,
    ),
    strict(
        "css-duplicate-font-names",
        "Finds a font that stands twice in one list",
        false,
    ),
    strict_warning(
        "css-duplicate-properties",
        "Finds a property that is set twice in one block",
        false,
    ),
    copied(
        "css-duplicate-selectors",
        "Finds the same selector twice in one file",
        false,
    ),
    strict(
        "css-duplicate-selectors-keyframe-block",
        "Finds the same step twice in one `@keyframes`",
        false,
    ),
    strict_warning("css-empty-block", "Finds empty CSS blocks", false),
    copied("css-empty-source", "Finds CSS files without a rule", false),
    copied(
        "css-excessive-selector-classes",
        "Finds selectors with more classes than `max_classes`",
        false,
    ),
    strict(
        "css-generic-font-names",
        "Finds font lists without a generic family such as `sans-serif` at the end",
        false,
    ),
    strict(
        "css-important-in-keyframe",
        "Finds `!important` in `@keyframes`, which browsers ignore",
        false,
    ),
    strict_warning("css-important-styles", "Forbids `!important` in CSS", false),
    strict(
        "css-invalid-direction-in-linear-gradient",
        "Finds directions that `linear-gradient()` does not know",
        false,
    ),
    strict(
        "css-invalid-grid-areas",
        "Finds `grid-template-areas` whose named areas are not rectangles",
        false,
    ),
    strict(
        "css-invalid-position-at-import-rule",
        "Finds an `@import` after other rules, which browsers ignore",
        false,
    ),
    strict_warning(
        "css-irregular-whitespace",
        "Finds unusual white space in CSS, such as a vertical tab",
        false,
    ),
    strict(
        "css-missing-var-function",
        "Finds custom properties that are used without `var()`",
        false,
    ),
    strict(
        "css-shorthand-property-overrides",
        "Finds a shorthand that overwrites a longer property before it",
        false,
    ),
    copied(
        "css-syntax",
        "Reports CSS that does not parse, so that no other css- rule could check it",
        false,
    ),
    strict(
        "css-unknown-at-rules",
        "Finds at-rules that do not exist",
        false,
    ),
    strict(
        "css-unknown-function",
        "Finds CSS functions that do not exist",
        false,
    ),
    strict(
        "css-unknown-media-feature-name",
        "Finds media features that do not exist",
        false,
    ),
    strict(
        "css-unknown-property",
        "Finds CSS properties that do not exist",
        false,
    ),
    strict(
        "css-unknown-pseudo-class",
        "Finds pseudo-classes that do not exist",
        false,
    ),
    strict(
        "css-unknown-pseudo-element",
        "Finds pseudo-elements that do not exist",
        false,
    ),
    strict(
        "css-unknown-type-selector",
        "Finds selectors for elements that do not exist",
        false,
    ),
    strict(
        "css-unknown-unit",
        "Finds CSS units that do not exist",
        false,
    ),
    strict(
        "css-unmatchable-anb-selector",
        "Finds `:nth-child()` formulas that match no element",
        false,
    ),
    strict_warning(
        "css-useless-escape-in-string",
        "Finds backslashes in CSS strings that do nothing",
        true,
    ),
    strict(
        "html-access-key",
        "Finds `accesskey` attributes, which clash with keyboard shortcuts",
        false,
    ),
    strict(
        "html-alt-text",
        "Finds images and other media without a text alternative",
        false,
    ),
    strict(
        "html-ambiguous-anchor-text",
        "Finds links whose text says nothing, such as `click here`",
        false,
    ),
    strict(
        "html-anchor-content",
        "Finds links without content for screen readers",
        false,
    ),
    strict(
        "html-aria-activedescendant-with-tabindex",
        "Finds `aria-activedescendant` without `tabindex`",
        false,
    ),
    strict(
        "html-aria-hidden-on-focusable",
        "Finds `aria-hidden=\"true\"` on elements that take the focus",
        false,
    ),
    strict(
        "html-aria-props-for-role",
        "Finds roles without the ARIA attributes that they require",
        false,
    ),
    strict(
        "html-aria-props-supported-by-role",
        "Finds ARIA attributes that the role does not support",
        false,
    ),
    strict(
        "html-aria-unsupported-elements",
        "Finds ARIA attributes on elements that do not support them",
        false,
    ),
    strict("html-autofocus", "Finds `autofocus` attributes", false),
    strict("html-button-type", "Finds buttons without a `type`", false),
    strict(
        "html-distracting-elements",
        "Finds `<marquee>` and `<blink>`",
        false,
    ),
    strict(
        "html-duplicate-attributes",
        "Finds an attribute that stands twice on one element",
        false,
    ),
    strict(
        "html-focusable-interactive",
        "Finds interactive roles on elements that cannot take the focus",
        false,
    ),
    strict(
        "html-header-scope",
        "Finds `scope` on elements other than `<th>`",
        false,
    ),
    strict(
        "html-heading-content",
        "Finds headings without content for screen readers",
        false,
    ),
    strict("html-html-lang", "Finds `<html>` without `lang`", false),
    copied(
        "html-iframe-sandbox",
        "Finds `<iframe>` without `sandbox`",
        false,
    ),
    strict(
        "html-iframe-title",
        "Finds `<iframe>` without `title`",
        false,
    ),
    strict(
        "html-interactive-element-to-noninteractive-role",
        "Finds interactive elements with a role that is not interactive",
        false,
    ),
    strict(
        "html-key-with-click-events",
        "Finds click handlers without a handler for the keyboard",
        false,
    ),
    strict(
        "html-key-with-mouse-events",
        "Finds mouse handlers without a handler for the focus",
        false,
    ),
    strict(
        "html-label-without-control",
        "Finds labels without text or without a control",
        false,
    ),
    strict(
        "html-media-caption",
        "Finds audio and video without captions",
        false,
    ),
    copied(
        "html-noninteractive-element-interactions",
        "Finds event handlers on elements that are not interactive",
        false,
    ),
    strict(
        "html-noninteractive-element-to-interactive-role",
        "Finds elements that are not interactive but have an interactive role",
        false,
    ),
    strict(
        "html-noninteractive-tabindex",
        "Finds `tabindex` on elements that are not interactive",
        false,
    ),
    strict("html-positive-tabindex", "Finds `tabindex` above 0", false),
    strict(
        "html-redundant-alt",
        "Finds `alt` texts with words such as `image` or `photo`",
        false,
    ),
    strict(
        "html-redundant-roles",
        "Finds roles that the element already has",
        false,
    ),
    copied(
        "html-restricted-elements",
        "Forbids the elements that you name",
        false,
    ),
    strict("html-script-url", "Finds `javascript:` links", false),
    strict(
        "html-semantic-elements",
        "Finds roles for which HTML has an element",
        false,
    ),
    strict(
        "html-static-element-interactions",
        "Finds event handlers on elements without a role",
        false,
    ),
    strict(
        "html-svg-without-title",
        "Finds `<svg>` elements without a title",
        false,
    ),
    copied(
        "html-sync-scripts",
        "Finds scripts that block the page",
        false,
    ),
    copied(
        "html-syntax",
        "Reports pages that do not parse, so that no other html- rule could check them",
        false,
    ),
    strict("html-valid-anchor", "Finds links that lead nowhere", false),
    strict(
        "html-valid-aria-props",
        "Finds ARIA attributes that do not exist",
        false,
    ),
    strict(
        "html-valid-aria-role",
        "Finds roles that do not exist",
        false,
    ),
    strict(
        "html-valid-aria-values",
        "Finds ARIA attributes with values that are not allowed",
        false,
    ),
    strict(
        "html-valid-autocomplete",
        "Finds `autocomplete` with values that are not allowed",
        false,
    ),
    strict(
        "html-valid-lang",
        "Finds `lang` with a language or country that does not exist",
        false,
    ),
    copied(
        "json-duplicate-dependencies",
        "Finds a package that stands twice in `package.json`",
        false,
    ),
    copied("json-empty-object-keys", "Finds empty keys in JSON", false),
    copied(
        "json-required-scripts",
        "Requires the scripts that you name in `package.json`",
        false,
    ),
    copied(
        "json-untrusted-licenses",
        "Finds dependencies with a licence that you do not trust",
        false,
    ),
];

pub(crate) const ENGINE_FAMILIES: &[&str] = &[
    "actionlint",
    "buf",
    "cargo",
    "checkstyle",
    "clang-tidy",
    "clippy",
    "dart",
    "gomod",
    "govet",
    "hadolint",
    "ktlint",
    "links",
    "mago",
    "markdown",
    "pmd",
    "rubocop",
    "rustc",
    "shellcheck",
    "sqruff",
    "swift-format",
    "swiftlint",
    "terraform",
    "tflint",
    "typos",
    "yaml",
];

pub(crate) const CUSTOM: &str = "custom/";

pub(crate) fn names_custom(name: &str, id: &str) -> bool {
    name == id || name.strip_prefix(CUSTOM) == Some(id)
}

pub(crate) fn is_built_in(id: &str) -> bool {
    meta(id).is_some() || ENGINE_FAMILIES.contains(&id)
}

pub(crate) fn is_of_another_tool(id: &str) -> bool {
    let family = id.split('/').next().unwrap_or(id);
    meta(id).is_none() && (matches!(family, "ruff" | "oxlint") || ENGINE_FAMILIES.contains(&family))
}

const OF_A_KOTLIN_FILE: &str = "ktlint/";

fn is_known(id: &str, custom: &[&str]) -> bool {
    let is_of_an_engine = id.split_once('/').is_some_and(|(family, rule)| {
        let is_rule = match family {
            "swift-format" => rasp_swift::format::lint::is_reporting(rule),
            "markdown" | "yaml" => false,
            _ => !rule.is_empty() && ENGINE_FAMILIES.contains(&family),
        };
        is_rule || id == OF_A_KOTLIN_FILE
    });
    let is_of_a_file =
        crate::tools::YAML_RULES.contains(&id) || crate::tools::markdown::IDS.contains(&id);
    is_of_an_engine
        || is_of_a_file
        || is_built_in(id)
        || custom.iter().any(|custom| names_custom(id, custom))
}

pub(crate) fn closest(name: &str, candidates: &[&str]) -> String {
    let closest = candidates
        .iter()
        .map(|candidate| (strsim::jaro_winkler(name, candidate), *candidate))
        .filter(|(score, _)| *score > 0.8)
        .max_by(|a, b| a.0.total_cmp(&b.0));
    closest.map_or_default(|(_, candidate)| format!(" (did you mean `{candidate}`?)"))
}

pub(crate) fn unknown(id: &str, place: &str, candidates: &[&str]) -> String {
    let hint = closest(id, candidates);
    format!("unknown rule `{id}`{place}{hint}; run `rasp rules` to list them")
}

fn unknown_swift_format(id: &str, rule: &str, place: &str) -> String {
    if rasp_swift::format::config::is_rule(rule) {
        return format!(
            "rule `{id}`{place} changes code, so `rasp fmt` applies it and `rasp lint` never reports it; set it under `rules` in [fmt.swift] or .swift-format"
        );
    }
    let names: Vec<String> = rasp_swift::format::lint::rules()
        .map(|rule| format!("swift-format/{rule}"))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    format!("unknown rule `{id}`{place}{}", closest(id, &names))
}

pub(crate) fn unknown_message(id: &str, place: &str, custom: &[&str]) -> Option<String> {
    if is_known(id, custom) {
        return None;
    }
    if let Some(rule) = id.strip_prefix("swift-format/") {
        return Some(unknown_swift_format(id, rule, place));
    }
    let own_settings = match id.split('/').next() {
        Some("ruff") => Some("[lint.python] in rasp.toml or in ruff.toml"),
        Some("oxlint") => Some("[lint.javascript.rules] in rasp.toml or in .oxlintrc.json"),
        _ if cfg!(feature = "js") && !place.is_empty() && crate::oxlint::rule(id).is_some() => {
            Some("[lint.javascript.rules] in rasp.toml or in .oxlintrc.json")
        }
        _ => None,
    };
    if let Some(own_settings) = own_settings {
        if place.is_empty() {
            return None;
        }
        return Some(format!(
            "rule `{id}`{place} does not belong there; set it under {own_settings}"
        ));
    }
    let candidates: Vec<&str> = CATALOG
        .iter()
        .map(|meta| meta.id)
        .chain(ENGINE_FAMILIES.iter().copied())
        .chain(crate::tools::YAML_RULES.iter().copied())
        .chain(crate::tools::markdown::IDS.iter().copied())
        .chain(custom.iter().copied())
        .collect();
    Some(unknown(id, place, &candidates))
}

pub(crate) fn check_ids<'a>(
    ids: impl IntoIterator<Item = &'a String>,
    place: &str,
    custom: &[&str],
) -> anyhow::Result<()> {
    if let Some(message) = ids
        .into_iter()
        .find_map(|id| unknown_message(id, place, custom))
    {
        anyhow::bail!("{message}");
    }
    Ok(())
}

enum Takes {
    Baseline,
    Classes,
    Count,
    Elements,
    Lists,
    Names,
    Patterns,
    Paths,
    Switch,
}

const IGNORE: &[(&str, Takes)] = &[("ignore", Takes::Names)];
const INPUTS: &[(&str, Takes)] = &[("input_components", Takes::Names)];

fn options_of(rule: &str) -> &'static [(&'static str, Takes)] {
    match rule {
        "max-lines" => &[("max", Takes::Count)],
        "max-file-size" => &[("max_bytes", Takes::Count)],
        "no-comments" => &[("allow", Takes::Patterns), ("examples", Takes::Switch)],
        "debug-leftovers" => &[("allow_paths", Takes::Paths)],
        "css-baseline" => &[
            ("available", Takes::Baseline),
            ("allow_at_rules", Takes::Names),
            ("allow_functions", Takes::Names),
            ("allow_media_conditions", Takes::Names),
            ("allow_properties", Takes::Names),
            ("allow_property_values", Takes::Lists),
            ("allow_selectors", Takes::Names),
        ],
        "css-excessive-selector-classes" => &[("max_classes", Takes::Classes)],
        "css-deprecated-media-type" => &[("allow", Takes::Names)],
        "css-empty-source" => &[("allow_comments", Takes::Switch)],
        "css-unknown-at-rules"
        | "css-unknown-function"
        | "css-unknown-property"
        | "css-unknown-pseudo-class"
        | "css-unknown-pseudo-element" => IGNORE,
        "html-ambiguous-anchor-text" => &[("words", Takes::Names)],
        "html-label-without-control" => &[
            ("input_components", Takes::Names),
            ("label_attributes", Takes::Names),
            ("label_components", Takes::Names),
        ],
        "html-redundant-roles" => &[("ignore_elements", Takes::Names)],
        "html-restricted-elements" => &[("elements", Takes::Elements)],
        "html-valid-aria-role" => &[
            ("allow_invalid_roles", Takes::Names),
            ("ignore_non_dom", Takes::Switch),
        ],
        "html-valid-autocomplete" => INPUTS,
        "json-required-scripts" => &[("required_scripts", Takes::Names)],
        "json-untrusted-licenses" => &[
            ("allow", Takes::Names),
            ("deny", Takes::Names),
            ("ignore_deprecated", Takes::Switch),
            ("require_fsf_libre", Takes::Switch),
            ("require_osi_approved", Takes::Switch),
        ],
        _ => &[],
    }
}

fn known_options(rule: &str) -> String {
    let names: Vec<String> = std::iter::once("level")
        .chain(options_of(rule).iter().map(|(name, _)| *name))
        .map(|name| format!("`{name}`"))
        .collect();
    match names.split_last() {
        Some((last, [])) => format!("it takes only {last}"),
        Some((last, before)) => format!("it takes {} and {last}", before.join(", ")),
        None => String::new(),
    }
}

fn holds_only_lists(value: &toml::Value) -> bool {
    let is_list = |value: &toml::Value| {
        let texts = value.as_array();
        texts.is_some_and(|texts| texts.iter().all(toml::Value::is_str))
    };
    let table = value.as_table();
    table.is_some_and(|table| table.values().all(is_list))
}

pub(crate) fn check_options(rule: &str, options: &toml::Table, place: &str) -> anyhow::Result<()> {
    for (key, value) in options {
        let Some((_, takes)) = options_of(rule).iter().find(|(name, _)| name == key) else {
            let known = known_options(rule);
            anyhow::bail!("unknown option `{key}` of rule `{rule}`{place}; {known}");
        };
        let texts = || {
            let values = value.as_array()?;
            values
                .iter()
                .map(toml::Value::as_str)
                .collect::<Option<Vec<_>>>()
        };
        let wanted = match takes {
            Takes::Baseline
                if !matches!(value.as_str(), Some("widely" | "newly"))
                    && value
                        .as_integer()
                        .is_none_or(|year| !(2015..=9999).contains(&year)) =>
            {
                "`widely`, `newly` or a year since 2015"
            }
            Takes::Count if value.as_integer().is_none_or(|count| count < 0) => {
                "a whole number that is not negative"
            }
            Takes::Classes
                if value
                    .as_integer()
                    .is_none_or(|count| u16::try_from(count).is_err()) =>
            {
                "a whole number from 0 to 65535"
            }
            Takes::Lists if !holds_only_lists(value) => "a table with lists of strings",
            Takes::Switch if !value.is_bool() => "`true` or `false`",
            Takes::Elements if !value.is_table() => "a table",
            Takes::Patterns | Takes::Paths | Takes::Names if texts().is_none() => {
                "a list of strings"
            }
            Takes::Patterns => {
                for pattern in texts().unwrap_or_default() {
                    if Regex::new(pattern).is_err() {
                        anyhow::bail!(
                            "`{key}` of rule `{rule}`{place} has an invalid pattern `{pattern}`"
                        );
                    }
                }
                continue;
            }
            Takes::Baseline
            | Takes::Classes
            | Takes::Count
            | Takes::Elements
            | Takes::Lists
            | Takes::Names
            | Takes::Paths
            | Takes::Switch => continue,
        };
        anyhow::bail!("`{key}` of rule `{rule}`{place} must be {wanted}, not `{value}`");
    }
    Ok(())
}

static BY_ID: LazyLock<FxHashMap<&str, &Meta>> =
    LazyLock::new(|| CATALOG.iter().map(|meta| (meta.id, meta)).collect());

pub(crate) fn meta(id: &str) -> Option<&'static Meta> {
    BY_ID.get(id).copied()
}

pub(crate) fn base_level(config: &Config, meta: &Meta) -> Severity {
    if let Some(level) = config.setting(meta.id).and_then(RuleSetting::level) {
        return level;
    }
    match config.preset {
        Preset::Recommended => meta.recommended,
        Preset::Strict => meta.strict,
        Preset::None => Severity::Off,
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Options {
    pub(crate) max_lines: usize,
    pub(crate) max_bytes: u64,
    pub(crate) comment_allow: Vec<Regex>,
    pub(crate) comments_in_examples: bool,
    pub(crate) debug_allow_paths: Vec<String>,
    pub(crate) by_language: BTreeMap<&'static str, toml::Table>,
    pub(crate) base: PathBuf,
}

impl Options {
    pub(crate) fn from_config(config: &Config) -> Self {
        Self::from_tables(|rule| config.setting(rule).and_then(RuleSetting::options))
    }

    pub(crate) fn from_tables<'a>(tables: impl Fn(&str) -> Option<&'a toml::Table>) -> Self {
        let int_option = |rule: &str, key: &str| {
            tables(rule)
                .and_then(|options| options.get(key))
                .and_then(toml::Value::as_integer)
        };
        let comment_allow = tables("no-comments")
            .and_then(|options| options.get("allow"))
            .and_then(toml::Value::as_array)
            .map_or_default(|values| {
                values
                    .iter()
                    .filter_map(toml::Value::as_str)
                    .filter_map(|p| Regex::new(p).ok())
                    .collect()
            });
        let debug_allow_paths = tables("debug-leftovers")
            .and_then(|options| options.get("allow_paths"))
            .and_then(toml::Value::as_array)
            .map_or_default(|values| {
                values
                    .iter()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            });
        Self {
            max_lines: int_option("max-lines", "max")
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(800),
            max_bytes: int_option("max-file-size", "max_bytes")
                .and_then(|v| u64::try_from(v).ok())
                .unwrap_or(1 << 20),
            comment_allow,
            comments_in_examples: tables("no-comments")
                .and_then(|options| options.get("examples"))
                .and_then(toml::Value::as_bool)
                .unwrap_or(false),
            debug_allow_paths,
            by_language: by_language::rules()
                .filter_map(|(id, _)| Some((*id, tables(id)?.clone())))
                .filter(|(_, options)| !options.is_empty())
                .collect(),
            base: PathBuf::new(),
        }
    }
}

const DIRECTIVES: &[&str] = &[
    "^#!",
    "^SPDX-[A-Za-z-]+:",
    r"^@(license|preserve|generated|jsx|jsxImportSource|jsxRuntime|refresh|vitest-environment|jest-environment|flow|format|noflip)\b",
    "^(eslint|eslint-disable|eslint-enable|eslint-disable-next-line|eslint-disable-line|global|globals|jshint|jscs|istanbul|c8|v8|tslint|prettier-ignore|biome-ignore|biome-ignore-all|biome-ignore-start|biome-ignore-end|oxlint-disable|oxlint-enable|deno-lint-ignore|deno-fmt-ignore|dprint-ignore|rasp-ignore|stylelint-disable|stylelint-enable|webpackChunkName|webpackIgnore|@vite-ignore|markdownlint-disable|markdownlint-enable|markdownlint-capture|markdownlint-restore|cspell:|spell-checker:|typos:)",
    r"^\[html-validate-(disable-next|disable-block|disable|enable)(\s[^\]]*)?\]$",
    r"^@ts-(ignore|expect-error|nocheck|check)\b",
    r"^<reference\s",
    r"^/\s*<reference\s",
    r"^(noqa|type:\s*ignore|pyright:|mypy:|ruff:|fmt:\s*(off|on|skip)|isort:|pylint:|pragma:|nosec|nosemgrep)",
    r"^-\*-.*-\*-$",
    "^(frozen_string_literal|encoding|coding)[:=]",
    r"^(go:|nolint|lint:ignore|\+build)",
    "^(rustfmt::skip|clippy::)",
    r"^(shellcheck\s|editorconfig-checker-|yaml-language-server:|zizmor:|swift-tools-version|swiftlint:|swift-format|syntax=|escape=|check=)",
    r"^(tflint-ignore|trivy:ignore|checkov:skip|kics-scan|hadolint\s)",
    r"^(region|endregion)\b",
    r"^(luacheck:|stylua:|selene:|scalafmt:|scalastyle:|credo:|styler:|cmake-(format|lint):|buf:lint:ignore|clang-format\s|coverage:ignore|dart format\s|ignore(_for_file)?:\s)",
    r"^@dart\s*=",
    r"^>\s*using\s",
    r"^(This file is automatically @generated|It is not intended for manual editing|Code generated .* DO NOT EDIT\.?$)",
];

static DIRECTIVE_SET: LazyLock<regex::RegexSet> =
    LazyLock::new(|| regex::RegexSet::new(DIRECTIVES).unwrap_or_else(|_| regex::RegexSet::empty()));

fn directive(body: &str) -> bool {
    if ["/*!", "#!", "--!"]
        .iter()
        .any(|mark| body.starts_with(mark))
    {
        return true;
    }
    let inner = body
        .trim_start_matches("<!--")
        .trim_end_matches("-->")
        .trim_start_matches(['/', '*', '#', '-', ';', '!', ' ', '\t'])
        .trim_end_matches(['*', '/', ' ', '\t'])
        .trim();
    DIRECTIVE_SET.is_match(inner)
}

pub(crate) fn no_comments(ctx: &FileCtx<'_>, options: &Options, out: &mut Vec<Finding>) {
    for comment in comments::every::of_a_file(ctx, options.comments_in_examples) {
        if directive(&comment.body)
            || options
                .comment_allow
                .iter()
                .any(|re| re.is_match(&comment.body))
        {
            continue;
        }
        let first = comment.body.lines().next().unwrap_or("");
        let preview: String = first.chars().take(60).collect();
        out.push(Finding::new(
            comment.start,
            comment.end,
            format!("comment found: {preview}"),
        ));
    }
}

static READ_BY_TOOLS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"\brubocop:|\bstandard:disable\b|@(?:openapi|swagger|api)\b|@[\w\\]+\(|^//\s*@[A-Z]|^#(?:SBATCH|PBS|BSUB)\b",
    )
    .ok()
});

static IMPORTS_C: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*(?:import\b[\s(]*)?"C"\s*(?:$|[;)]|//|/\*)"#).ok());

static OUTPUT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("(?i)output:").ok());

fn shows_an_output(text: &str) -> bool {
    OUTPUT.as_ref().is_none_or(|regex| regex.is_match(text))
}

static READS_MAKEFILE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"MAKEFILE_LIST|\b(?:grep|sed|awk)\b[^\n]*\b[Mm]akefile\b").ok());

fn is_in_a_doctest(ctx: &FileCtx<'_>, comment: &Comment) -> bool {
    const LONGEST_DOC: usize = 400;
    if ctx.lang != Lang::Rust {
        return false;
    }
    if !comment.body.starts_with("//") {
        return comment.body.contains("```");
    }
    let before = ctx.text.get(..comment.start).unwrap_or("");
    let before = before.rfind('\n').and_then(|line| before.get(..line));
    let doc = before
        .unwrap_or("")
        .lines()
        .rev()
        .take(LONGEST_DOC)
        .take_while(|line| line.trim_start().starts_with("//"));
    let (mut fences, mut length) = (0_usize, 0_usize);
    for line in doc {
        fences += usize::from(line.contains("```"));
        length += 1;
    }
    fences % 2 == 1 || (fences > 0 && length == LONGEST_DOC)
}

fn is_read_by_a_program(ctx: &FileCtx<'_>, comment: &Comment) -> bool {
    let (start, is_read) = ctx.last_comment.get();
    if start == Some(comment.start) {
        return is_read;
    }
    let is_read = reads(ctx, comment);
    ctx.last_comment.set((Some(comment.start), is_read));
    is_read
}

fn reads(ctx: &FileCtx<'_>, comment: &Comment) -> bool {
    let is_read_whole = *ctx.reads_comments.get_or_init(|| {
        match crate::grammars::read_as(ctx.path, ctx.text, ctx.lang) {
            Lang::Go => {
                IMPORTS_C
                    .as_ref()
                    .is_none_or(|regex| regex.is_match(ctx.text))
                    || (ctx.path.ends_with("_test.go") && shows_an_output(ctx.text))
            }
            Lang::Shell => crate::quoting::may_read_its_comments(ctx.text),
            Lang::Makefile => READS_MAKEFILE
                .as_ref()
                .is_none_or(|regex| regex.is_match(ctx.text)),
            _ => false,
        }
    });
    is_read_whole
        || is_in_a_doctest(ctx, comment)
        || directive(&comment.body)
        || READ_BY_TOOLS
            .as_ref()
            .is_some_and(|regex| regex.is_match(&comment.body))
}

const LONGEST_ASIDE: usize = 500;
const EM_DASH: &str = "\u{2014}";

fn is_in_a_range(before: &str, after: &str) -> bool {
    let is_digit = |c: char| c.is_ascii_digit();
    let mut near = before.chars().rev().take(LONGEST_ASIDE);
    let last = near.find(|c| *c != ' ');
    let mut near = after.chars().take(LONGEST_ASIDE);
    last.is_some_and(is_digit) && near.find(|c| *c != ' ').is_some_and(is_digit)
}

fn is_in_a_name(before: &str, after: &str) -> bool {
    let is_path = |side: &mut dyn Iterator<Item = char>| {
        side.take(LONGEST_ASIDE)
            .take_while(|c| !c.is_whitespace())
            .any(|c| "/\\=@_#&".contains(c))
    };
    is_path(&mut before.chars().rev()) || is_path(&mut after.chars())
}

struct LineQuotes<'a> {
    text: &'a str,
    start: usize,
    end: usize,
    at: usize,
    before: [usize; 3],
    total: [usize; 3],
}

impl<'a> LineQuotes<'a> {
    const fn new(text: &'a str) -> Self {
        Self {
            text,
            start: 0,
            end: 0,
            at: 0,
            before: [0; 3],
            total: [0; 3],
        }
    }

    fn count(&self, from: usize, to: usize) -> [usize; 3] {
        let bytes = self.text.as_bytes();
        let is_letter = |at: Option<usize>| {
            at.and_then(|at| bytes.get(at))
                .is_some_and(|byte| byte.is_ascii_alphanumeric() || !byte.is_ascii())
        };
        let mut found = [0; 3];
        for (by, byte) in bytes.get(from..to).unwrap_or(&[]).iter().enumerate() {
            let at = from + by;
            match byte {
                b'"' => found[0] += 1,
                b'`' => found[1] += 1,
                b'\'' if !(is_letter(at.checked_sub(1)) && is_letter(Some(at + 1))) => {
                    found[2] += 1;
                }
                _ => {}
            }
        }
        found
    }

    fn hold(&mut self, (from, to): (usize, usize), at: usize, kinds: usize) -> bool {
        if at >= self.end || self.start < from {
            let before = self.text.as_bytes().get(from..at).unwrap_or(&[]);
            self.start = from + memchr::memrchr(b'\n', before).map_or(0, |line| line + 1);
            let rest = self.text.as_bytes().get(at..to).unwrap_or(&[]);
            self.end = at + memchr::memchr(b'\n', rest).unwrap_or(rest.len());
            self.at = self.start;
            self.before = [0; 3];
            self.total = self.count(self.start, self.end);
        }
        let more = self.count(self.at, at);
        self.at = at;
        for (sum, more) in self.before.iter_mut().zip(more) {
            *sum += more;
        }
        let odd = |count: &usize| count % 2 == 1;
        self.before.iter().take(kinds).any(odd) || self.total.iter().take(kinds).any(odd)
    }
}

fn between_words(text: &str, from: usize, start: usize, end: usize) -> bool {
    const QUOTES: [char; 5] = ['"', '\'', '`', '(', ')'];
    let before = text.get(from..start).unwrap_or("");
    let after = text.get(end..).unwrap_or("");
    let is_inside = |c: &char| !matches!(c, '\n' | '|');
    let is_quoted = before.ends_with(QUOTES) && after.starts_with(QUOTES);
    let is_in_a_run = before.ends_with(EM_DASH) || after.starts_with(EM_DASH);
    !is_quoted
        && !is_in_a_run
        && !is_in_a_range(before, after)
        && !is_in_a_name(before, after)
        && before
            .chars()
            .rev()
            .take(LONGEST_ASIDE)
            .take_while(is_inside)
            .any(char::is_alphanumeric)
        && after
            .chars()
            .take(LONGEST_ASIDE)
            .take_while(is_inside)
            .any(char::is_alphanumeric)
}

pub(crate) fn no_em_dash(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if ctx.glance.is_ascii {
        return;
    }
    let bytes = ctx.text.as_bytes();
    let mut found = memchr::memmem::find_iter(bytes, EM_DASH.as_bytes()).peekable();
    if found.peek().is_none() {
        return;
    }
    let mut quotes = LineQuotes::new(ctx.text);
    for at in found {
        let end = at + EM_DASH.len();
        let fixable = match ctx.place(at) {
            Place::Comment => ctx.comment(at).is_some_and(|comment| {
                let mark = if comment.body.starts_with("#'") { 2 } else { 0 };
                !quotes.hold((comment.start + mark, comment.end), at, 3)
                    && !is_read_by_a_program(ctx, &comment)
                    && between_words(ctx.text, comment.start, at, end)
            }),
            Place::Prose => {
                let kinds = if ctx.lang == Lang::Markdown { 1 } else { 3 };
                !quotes.hold((0, ctx.text.len()), at, kinds) && between_words(ctx.text, 0, at, end)
            }
            Place::Code | Place::Value => false,
        };
        let finding = Finding::new(
            at,
            end,
            "em-dash found; use a comma, colon or separate sentence",
        );
        if !fixable {
            out.push(finding);
            continue;
        }
        let spaces = |side: &[u8]| side.iter().take_while(|byte| **byte == b' ').count();
        let before = bytes.get(..at).unwrap_or(&[]);
        let start = before
            .iter()
            .rposition(|byte| *byte != b' ')
            .map_or(0, |last| last + 1);
        out.push(finding.with_span_fix(start, end + spaces(bytes.get(end..).unwrap_or(&[])), ", "));
    }
}

trait SpanFix {
    fn with_span_fix(self, start: usize, end: usize, replacement: &str) -> Self;
}

impl SpanFix for Finding {
    fn with_span_fix(mut self, start: usize, end: usize, replacement: &str) -> Self {
        self.fix = Some(crate::diagnostic::Fix {
            start,
            end,
            replacement: replacement.to_owned(),
        });
        self
    }
}

struct Secret {
    name: &'static str,
    marks: &'static [&'static str],
    pattern: &'static str,
    regex: OnceLock<Option<Regex>>,
}

impl Secret {
    const fn new(
        name: &'static str,
        marks: &'static [&'static str],
        pattern: &'static str,
    ) -> Self {
        Self {
            name,
            marks,
            pattern,
            regex: OnceLock::new(),
        }
    }

    fn regex(&self) -> Option<&Regex> {
        self.regex
            .get_or_init(|| Regex::new(self.pattern).ok())
            .as_ref()
    }

    fn all_in(text: &str) -> impl Iterator<Item = (&'static str, &'static Regex)> {
        SECRETS
            .iter()
            .filter(|secret| holds(text, secret.marks))
            .filter_map(|secret| Some((secret.name, secret.regex()?)))
    }
}

const CLOUDFLARE_IN_ANY_CASE: [&str; 24] = [
    "udfl", "udfL", "udFl", "udFL", "uDfl", "uDfL", "uDFl", "uDFL", "Udfl", "UdfL", "UdFl", "UdFL",
    "UDfl", "UDfL", "UDFl", "UDFL", "cf_", "cF_", "Cf_", "CF_", "cf-", "cF-", "Cf-", "CF-",
];

static SECRETS: [Secret; 12] = [
    Secret::new(
        "AWS access key",
        &["AKIA", "ASIA"],
        r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b",
    ),
    Secret::new(
        "GitHub token",
        &["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"],
        r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{36,}|\bghs_[0-9]+_eyJ[A-Za-z0-9_.-]{20,}|\bgithub_pat_[A-Za-z0-9_]{60,}",
    ),
    Secret::new(
        "GitLab token",
        &["glpat-"],
        r"\bglpat-[A-Za-z0-9_-]{20,}(?:\.[0-9a-z]{2}\.[0-9a-z]{9}|\.[0-9a-z]{9})?",
    ),
    Secret::new(
        "Slack token",
        &["xoxa-", "xoxb-", "xoxp-", "xoxo-", "xoxs-", "xoxr-"],
        r"\bxox[abposr]-[A-Za-z0-9-]{10,}",
    ),
    Secret::new(
        "Stripe live key",
        &["_live_"],
        r"\b(?:sk|rk)_live_[A-Za-z0-9]{20,}",
    ),
    Secret::new(
        "Anthropic key",
        &["sk-ant-"],
        r"\bsk-ant-(?:api|admin)\d{2}-[A-Za-z0-9_-]{40,}",
    ),
    Secret::new(
        "OpenAI key",
        &["sk-proj-", "sk-svcacct-", "sk-admin-", "T3BlbkFJ"],
        r"\bsk-(?:proj|svcacct|admin)-[A-Za-z0-9_-]{40,}|\bsk-[A-Za-z0-9]{20}T3BlbkFJ[A-Za-z0-9]{20}\b",
    ),
    Secret::new("Google API key", &["AIza"], r"\bAIza[0-9A-Za-z_-]{35}\b"),
    Secret::new("npm token", &["npm_"], r"\bnpm_[A-Za-z0-9]{36}\b"),
    Secret::new(
        "Cloudflare key",
        &["cfk_", "cfut_", "cfat_", "v1.0-"],
        r"\bcf(?:k|ut|at)_[A-Za-z0-9_-]{40,}|\bv1\.0-[0-9a-f]{24}-[0-9a-f]{146}\b",
    ),
    Secret::new(
        "Cloudflare key",
        &CLOUDFLARE_IN_ANY_CASE,
        r#"(?i)(?:cloudflare[a-z0-9_.-]{0,20}?|\bcf[_-])(?:api|auth|global)[_-]?(?:api[_-]?)?(?:key|token)["']?\s{0,3}(?::|=>|=)\s{0,3}["'`]?([0-9a-f]{37}|[a-z0-9_-]{40})(?:[^a-z0-9_-]|$)"#,
    ),
    Secret::new(
        "JSON Web Token",
        &["eyJ"],
        r"\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{40,}",
    ),
];

const PRIVATE_KEY_MARKS: &[&str] = &["PRIVATE KEY", private_key::ENCODED_START];

const EXAMPLES: &[&str] = &[
    "16C7e42F292c6912E7710c838347Ae178B4a",
    "1B4a2e77838347a7E420ce178F2E7c6912E16924",
];

fn is_an_example(token: &str) -> bool {
    let body = token.get(SECRET_SHOWN_CHARS..).unwrap_or(token);
    let is_of_a_token = |c: char| c.is_ascii_digit() || c.is_ascii_uppercase();
    !body.contains(is_of_a_token)
        || token.starts_with('A') && token.ends_with("EXAMPLE")
        || EXAMPLES.iter().any(|example| body.starts_with(example))
        || private_key::is_filled_up(&body.replace('-', ""))
        || is_an_open_web_token(token)
}

fn is_an_open_web_token(token: &str) -> bool {
    let mut parts = token.split('.');
    let (Some(head), Some(claims), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    if !head.starts_with("eyJ") {
        return false;
    }
    let object = |part: &str| -> Option<serde_json::Map<String, serde_json::Value>> {
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).ok()?).ok()
    };
    let (Some(head), Some(claims)) = (object(head), object(claims)) else {
        return true;
    };
    let says = |name: &str| claims.get(name).and_then(serde_json::Value::as_str);
    !head.contains_key("alg")
        || says("sub") == Some("1234567890")
        || says("iss") == Some("supabase-demo")
        || says("role") == Some("anon")
        || claims
            .get("exp")
            .and_then(serde_json::Value::as_f64)
            .map_or_else(
                || {
                    !NAMES_A_HOLDER
                        .iter()
                        .any(|claim| claims.contains_key(*claim))
                },
                |end| end < START_OF_2027,
            )
}

const START_OF_2027: f64 = 1_798_761_600.0;

const NAMES_A_HOLDER: [&str; 13] = [
    "azp",
    "client_id",
    "email",
    "id",
    "jti",
    "permissions",
    "role",
    "roles",
    "scope",
    "scopes",
    "sub",
    "user_id",
    "userId",
];

fn is_a_word_for_a_key(key: &str) -> bool {
    key.bytes().filter(u8::is_ascii_digit).count() < DIGITS_IN_A_KEY
}

const DIGITS_IN_A_KEY: usize = 2;

fn secrets_by<'t>(pattern: &'t Regex, text: &'t str) -> impl Iterator<Item = Match<'t>> {
    let is_named = pattern.captures_len() > 1;
    pattern.find_iter(text).filter_map(move |found| {
        if !is_named {
            return Some(found);
        }
        pattern
            .captures_at(text, found.start())?
            .get(1)
            .filter(|key| !is_a_word_for_a_key(key.as_str()))
    })
}

static SECRET_HINT: LazyLock<Option<AhoCorasick>> = LazyLock::new(|| {
    AhoCorasick::builder()
        .kind(Some(AhoCorasickKind::ContiguousNFA))
        .match_kind(MatchKind::LeftmostFirst)
        .build(
            SECRETS
                .iter()
                .flat_map(|secret| secret.marks)
                .chain(PRIVATE_KEY_MARKS),
        )
        .ok()
});

fn may_hold_a_secret(text: &str) -> bool {
    SECRET_HINT.as_ref().is_none_or(|hint| hint.is_match(text))
}

pub(crate) fn secrets(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if !may_hold_a_secret(ctx.text) {
        return;
    }
    for (name, re) in Secret::all_in(ctx.text) {
        for found in secrets_by(re, ctx.text) {
            if is_an_example(found.as_str()) {
                continue;
            }
            out.push(Finding::new(
                found.start(),
                found.end(),
                format!("possible {name} committed"),
            ));
        }
    }
    out.extend(
        private_key::find(ctx.text)
            .into_iter()
            .chain(private_key::find_encoded(ctx.text))
            .map(|key| Finding::new(key.start, key.end, "possible private key committed")),
    );
}

const SECRET_SHOWN_CHARS: usize = 4;

const LINE_SHOWN_CHARS: usize = 240;

pub(crate) fn shown_line(line: &str) -> String {
    let shown = mask_secrets(line);
    if shown.len() <= LINE_SHOWN_CHARS {
        return shown.into_owned();
    }
    shown.chars().take(LINE_SHOWN_CHARS).collect()
}

pub(crate) fn mask_secrets(line: &str) -> Cow<'_, str> {
    let may_hold_a_secret = may_hold_a_secret(line);
    if !may_hold_a_secret && !private_key::may_start_in(line) {
        return Cow::Borrowed(line);
    }
    let mut hidden: Vec<(usize, usize)> = may_hold_a_secret
        .then(|| Secret::all_in(line))
        .into_iter()
        .flatten()
        .flat_map(|(_, re)| secrets_by(re, line).map(|found| found.range()))
        .chain(private_key::to_hide(line))
        .filter_map(|secret| {
            let (shown, _) = line
                .get(secret.clone())?
                .char_indices()
                .nth(SECRET_SHOWN_CHARS)?;
            Some((secret.start + shown, secret.end))
        })
        .collect();
    if hidden.is_empty() {
        return Cow::Borrowed(line);
    }
    hidden.sort_unstable();
    let mut hidden = hidden.into_iter().peekable();
    let mut hidden_to = 0;
    Cow::Owned(
        line.char_indices()
            .map(|(at, c)| {
                while let Some((_, end)) = hidden.next_if(|&(start, _)| start <= at) {
                    hidden_to = hidden_to.max(end);
                }
                if at < hidden_to { '*' } else { c }
            })
            .collect(),
    )
}

fn holds(text: &str, literals: &[&str]) -> bool {
    literals
        .iter()
        .any(|literal| memchr::memmem::find(text.as_bytes(), literal.as_bytes()).is_some())
}

pub(crate) fn conflict_markers(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if !ctx.glance.may_hold_markers || !holds(ctx.text, &["<<<<<<<", ">>>>>>>", "|||||||"]) {
        return;
    }
    let mut offset = 0;
    for line in ctx.text.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        let marker = (trimmed.starts_with("<<<<<<< ") || trimmed == "<<<<<<<")
            || trimmed.starts_with(">>>>>>> ")
            || trimmed.starts_with("||||||| ");
        if marker {
            out.push(Finding::new(
                offset,
                offset + trimmed.len(),
                "merge conflict marker",
            ));
        }
        offset += line.len();
    }
}

pub(crate) const fn is_invisible(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{FEFF}' | '\u{00AD}')
}

const fn is_joined_script(c: char) -> bool {
    matches!(
        c,
        '\u{0600}'..='\u{109F}'
            | '\u{1780}'..='\u{18AF}'
            | '\u{1900}'..='\u{1C7F}'
            | '\u{1CD0}'..='\u{1CFF}'
            | '\u{A800}'..='\u{AAFF}'
            | '\u{ABC0}'..='\u{ABFF}'
            | '\u{FB50}'..='\u{FDFF}'
            | '\u{FE70}'..='\u{FEFC}'
            | '\u{10A00}'..='\u{11FFF}'
            | '\u{1E900}'..='\u{1E95F}'
    )
}

const fn is_unspaced_script(c: char) -> bool {
    matches!(
        c,
        '\u{0E00}'..='\u{0EFF}'
            | '\u{1000}'..='\u{109F}'
            | '\u{1780}'..='\u{17FF}'
            | '\u{1950}'..='\u{19DF}'
            | '\u{1A20}'..='\u{1AAF}'
            | '\u{A9E0}'..='\u{A9FF}'
            | '\u{AA60}'..='\u{AADF}'
    )
}

const fn is_pictograph(c: char) -> bool {
    matches!(
        c,
        '\u{00A9}' | '\u{00AE}' | '\u{3030}' | '\u{303D}' | '\u{3297}' | '\u{3299}'
            | '\u{2190}'..='\u{2BFF}'
            | '\u{1F000}'..='\u{1FAFF}'
    )
}

const fn ends_pictograph(c: char) -> bool {
    is_pictograph(c) || matches!(c, '\u{FE0F}' | '\u{E0020}'..='\u{E007F}')
}

fn shapes_text(c: char, before: Option<char>, after: Option<char>) -> bool {
    let beside =
        |in_script: fn(char) -> bool| before.is_some_and(in_script) || after.is_some_and(in_script);
    match c {
        '\u{200B}' => beside(is_unspaced_script),
        '\u{200C}' => beside(is_joined_script),
        '\u{200D}' => {
            beside(is_joined_script)
                || (before.is_some_and(ends_pictograph) && after.is_some_and(is_pictograph))
        }
        _ => false,
    }
}

pub(crate) fn invisible_unicode(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if ctx.glance.is_ascii {
        return;
    }
    let is_page = ctx.lang == Lang::Html || has_extension(ctx.path, &["xml", "svg", "xhtml"]);
    let (mut last_visible, mut run_end) = (None, 0);
    let mut next_visible = (0, None);
    for at in memchr::memchr3_iter(0xC2, 0xE2, 0xEF, ctx.text.as_bytes()) {
        let Some(c) = ctx
            .text
            .get(at..)
            .and_then(|rest| rest.chars().next())
            .filter(|c| is_invisible(*c) && !(at == 0 && *c == '\u{FEFF}'))
        else {
            continue;
        };
        let end = at + c.len_utf8();
        let before = ctx.text.get(..at).and_then(|text| text.chars().next_back());
        let after = ctx.text.get(end..).and_then(|text| text.chars().next());
        if run_end != at || at == 0 {
            last_visible = before;
        }
        run_end = end;
        if shapes_text(c, before, after) {
            continue;
        }
        let finding = Finding::new(
            at,
            end,
            format!("invisible character U+{:04X}", u32::from(c)),
        );
        if at >= next_visible.0 {
            let after = ctx.text.get(end..).unwrap_or("");
            next_visible = after
                .char_indices()
                .find(|&(_, next)| !is_invisible(next))
                .map_or((ctx.text.len(), None), |(by, next)| (end + by, Some(next)));
        }
        let place = ctx.place(at);
        let is_read = |comment: Cow<'_, Comment>| is_read_by_a_program(ctx, &comment);
        let reason = if is_page && place != Place::Comment || place == Place::Value {
            Some(keep::VALUE)
        } else if place == Place::Comment && ctx.comment(at).is_some_and(is_read) {
            Some("not fixed: a program reads this comment")
        } else if holds_apart(c, place, last_visible, next_visible.1) {
            Some("not fixed: it keeps two characters apart")
        } else if place == Place::Code && may_be_in_a_name(ctx.lang, c) {
            Some("not fixed: it may be part of a name")
        } else {
            None
        };
        out.push(match reason {
            Some(reason) => finding.without_fix(reason),
            None => finding.with_fix(""),
        });
    }
}

fn holds_apart(c: char, place: Place, before: Option<char>, after: Option<char>) -> bool {
    let is_mark = |c: char| c.is_ascii_punctuation();
    if place != Place::Code {
        return [before, after].into_iter().flatten().any(is_mark);
    }
    let is_operator = |c: char| is_mark(c) && !"()[]{},;".contains(c);
    let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    let both = |is: &dyn Fn(char) -> bool| before.is_some_and(is) && after.is_some_and(is);
    matches!(c, '\u{FEFF}' | '\u{200C}' | '\u{200D}') && (both(&is_word) || both(&is_operator))
}

const fn may_be_in_a_name(lang: Lang, c: char) -> bool {
    match lang {
        Lang::Swift | Lang::C | Lang::Cpp => true,
        _ => lang.is_js_family() && matches!(c, '\u{200C}' | '\u{200D}'),
    }
}

pub(crate) fn no_smart_quotes(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if ctx.glance.is_ascii || !ctx.lang.is_code() {
        return;
    }
    for at in memchr::memmem::find_iter(ctx.text.as_bytes(), b"\xE2\x80") {
        let Some(c) = ctx.text.get(at..).and_then(|rest| rest.chars().next()) else {
            continue;
        };
        let replacement = match c {
            '\u{2018}' | '\u{2019}' => "'",
            '\u{201C}' | '\u{201D}' => "\"",
            _ => continue,
        };
        let finding = Finding::new(at, at + c.len_utf8(), "curly quote in code");
        out.push(if ctx.place(at) == Place::Value {
            finding
        } else {
            finding.with_fix(replacement)
        });
    }
}

static DEBUG_JS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\bconsole\.(?:log|debug|trace|dir)\s*\(|^\s*debugger\s*;?\s*$").ok()
});
static DEBUG_PY: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\bbreakpoint\(\)|\bpdb\.set_trace\(\)|^\s*import i?pdb\b").ok());
static DEBUG_RS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\bdbg!\s*\(").ok());
static DEBUG_RB: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\bbinding\.(?:pry|irb)\b|\bbyebug\b").ok());

fn is_in_a_comment(ctx: &FileCtx<'_>, at: usize) -> bool {
    let lexed = ctx.lexed();
    if lexed.has_doubtful_comments || lexed.comment_at(at).is_none() {
        return false;
    }
    let may_hold_markup = matches!(ctx.lang, Lang::JavaScript | Lang::TypeScript)
        && (ctx.text.contains("</") || ctx.text.contains("/>"));
    !may_hold_markup || ctx.places().is_in_a_parsed_comment(at)
}

pub(crate) fn debug_leftovers(ctx: &FileCtx<'_>, options: &Options, out: &mut Vec<Finding>) {
    if options
        .debug_allow_paths
        .iter()
        .any(|prefix| ctx.path.starts_with(prefix.as_str()))
    {
        return;
    }
    let (literals, re): (&[&str], _) = match ctx.lang {
        lang if lang.is_js_family() => (&["console.", "debugger"], &DEBUG_JS),
        Lang::Python => (&["breakpoint()", "pdb"], &DEBUG_PY),
        Lang::Rust => (&["dbg!"], &DEBUG_RS),
        Lang::Ruby => (&["binding.", "byebug"], &DEBUG_RB),
        _ => return,
    };
    if !holds(ctx.text, literals) {
        return;
    }
    let Some(re) = re.as_ref() else { return };
    let mut offset = 0;
    for line in ctx.text.split_inclusive('\n') {
        for found in re.find_iter(line) {
            let start = offset + found.start();
            let at = start + found.as_str().len() - found.as_str().trim_start().len();
            if ctx.lexed().in_string(at) || is_in_a_comment(ctx, at) {
                continue;
            }
            out.push(Finding::new(
                start,
                start + found.as_str().trim_end().len(),
                format!("debug leftover `{}`", found.as_str().trim()),
            ));
        }
        offset += line.len();
    }
}

fn holds_trailing_whitespace(bytes: &[u8]) -> bool {
    const AT_ONCE: usize = 1024;
    let blank = |byte: u8| u8::from(byte == b' ') | u8::from(byte == b'\t');
    let line_end = |byte: u8| u8::from(byte == b'\n') | u8::from(byte == b'\r');
    let next = bytes.get(1..).unwrap_or_default();
    let mut chunks = bytes.chunks(AT_ONCE).zip(next.chunks(AT_ONCE));
    let found = chunks.any(|(before, after)| {
        let pairs = before.iter().zip(after);
        pairs.fold(0, |found, (byte, next)| {
            found | (blank(*byte) & line_end(*next))
        }) > 0
    });
    found || bytes.last().is_some_and(|byte| blank(*byte) > 0)
}

const PATCHES: &[&str] = &["patch", "diff"];
const BATCH_FILES: &[&str] = &["bat", "cmd"];
const ESCAPED_BLANK: &str = "not fixed: the next line would join this one";
const ELIXIR: &[&str] = &["ex", "exs"];
const TABLES: &[&str] = &["csv", "tsv", "tab", "psv"];

pub(crate) fn trailing_whitespace(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if !ctx.glance.may_end_in_blanks
        || ctx.lang == Lang::Markdown
        || has_extension(ctx.path, PATCHES)
        || has_extension(ctx.path, TABLES)
    {
        return;
    }
    let bytes = ctx.text.as_bytes();
    if !holds_trailing_whitespace(bytes) {
        return;
    }
    let spaces = Spaces::new(ctx);
    let mut start = 0;
    for end in memchr::memchr_iter(b'\n', bytes).chain([bytes.len()]) {
        let line = ctx.text.get(start..end).unwrap_or("");
        if matches!(line.as_bytes().last(), Some(b' ' | b'\t' | b'\r')) {
            let content = line.trim_end_matches('\r');
            let kept = content.trim_end_matches([' ', '\t', '\r']);
            let run = content.get(kept.len()..).unwrap_or("");
            if let Some(blank) = run.find([' ', '\t']) {
                let (from, to) = (start + kept.len() + blank, start + content.len());
                let finding = Finding::new(from, to, "trailing whitespace");
                out.push(if ctx.lang == Lang::PowerShell && kept.ends_with('`') {
                    finding.without_fix(ESCAPED_BLANK)
                } else if !ctx.is_read_exactly(from) && ctx.literals().keeps_blank(ctx.text, from) {
                    finding.without_fix(ctx.literals().reason())
                } else if spaces.keep(from, to) && !ctx.is_read_by_literals_alone(to) {
                    finding.without_fix(spaces.reason(to))
                } else {
                    finding.with_fix("\r".repeat(run.matches('\r').count() - blank))
                });
            }
        }
        start = end + 1;
    }
}

pub(crate) fn final_newline(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    let text = ctx.text;
    if text.is_empty() {
        return;
    }
    let is_batch = has_extension(ctx.path, BATCH_FILES);
    let blank = |c: char| matches!(c, '\n' | '\r' | ' ' | '\t');
    let ends = text.ends_with('\n');
    let last_line = text.rfind('\n').map_or(0, |at| at + 1);
    let trimmed = text.trim_end_matches(blank);
    let keeps_its_end = has_extension(ctx.path, PATCHES) || trimmed.is_empty();
    let ends_blank = last_line > 0
        && text.get(last_line..).unwrap_or("").trim().is_empty()
        && (ends || !keeps_its_end);
    let (finding, replacement) = if ends_blank {
        let tail = text.get(trimmed.len()..).unwrap_or("");
        let newline = if tail.contains("\r\n") { "\r\n" } else { "\n" };
        let lines = memchr::memchr_iter(b'\n', tail.as_bytes()).count();
        if keeps_its_end || ends && lines <= 1 {
            return;
        }
        let start = trimmed.len() + tail.find(['\r', '\n']).unwrap_or(0);
        let message = if ends {
            "extra blank lines at end of file"
        } else {
            "missing final newline"
        };
        (Finding::new(start, text.len(), message), newline)
    } else {
        let returns = is_batch || mostly_ends_in_crlf(text);
        let finding = Finding::new(text.len(), text.len(), "missing final newline");
        (finding, if returns { "\r\n" } else { "\n" })
    };
    let reason = if ends_blank && has_extension(ctx.path, TABLES) {
        Some(keep::VALUE)
    } else if (ctx.lang == Lang::Php || !ctx.is_read_exactly(text.len()))
        && ctx.literals().keeps_end(text)
    {
        Some(ctx.literals().reason())
    } else if ends_blank && keeps_blank_lines(ctx)
        || !ends
            && !is_whole_table(ctx)
            && !ctx.is_read_by_literals_alone(text.len())
            && keeps_missing_newline(ctx)
    {
        Some(ctx.places().reason(text.len()))
    } else {
        None
    };
    out.push(match reason {
        Some(reason) => finding.without_fix(reason),
        None => finding.with_fix(replacement),
    });
}

fn is_whole_table(ctx: &FileCtx<'_>) -> bool {
    has_extension(ctx.path, TABLES)
        && memchr::memchr_iter(b'"', ctx.text.as_bytes())
            .count()
            .is_multiple_of(2)
}

fn mostly_ends_in_crlf(text: &str) -> bool {
    let lines = memchr::memchr_iter(b'\n', text.as_bytes()).count();
    memchr::memmem::find_iter(text.as_bytes(), b"\r\n").count() * 2 > lines
}

pub(crate) fn no_crlf(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if has_extension(ctx.path, PATCHES) || has_extension(ctx.path, BATCH_FILES) {
        return;
    }
    let kept = LazyCell::new(|| {
        if ctx.is_read_exactly(ctx.text.len()) {
            return None;
        }
        let literals = ctx.literals();
        literals
            .keeps_carriage_returns(ctx.path, ctx.text)
            .then(|| literals.reason())
    });
    for at in memchr::memmem::find_iter(ctx.text.as_bytes(), b"\r\n") {
        let returns = ctx.text.get(..=at).unwrap_or("");
        let start = returns.trim_end_matches('\r').len();
        let finding = Finding::new(at, at + 2, "CRLF line ending");
        let is_value = || !reads_crlf_as_lf(ctx.lang) && ctx.places().keep_line_end(at);
        out.push(match *kept {
            Some(reason) => finding.without_fix(reason),
            None if is_value() => finding.without_fix(ctx.places().reason(at)),
            None => finding.with_span_fix(start, at + 2, "\n"),
        });
    }
}

pub(crate) fn max_lines(
    ctx: &FileCtx<'_>,
    options: &Options,
    lines: usize,
    out: &mut Vec<Finding>,
) {
    let count = if ctx.text.ends_with('\n') {
        lines.saturating_sub(1)
    } else {
        lines
    };
    if count > options.max_lines {
        out.push(Finding::new(
            0,
            0,
            format!("{count} lines, budget is {}", options.max_lines),
        ));
    }
}

static TODO: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\b(?:TODO|FIXME|XXX|HACK)\b").ok());

pub(crate) fn todo_comments(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    let Some(re) = TODO.as_ref() else { return };
    if !re.is_match(ctx.text) {
        return;
    }
    for comment in comments::every::of_code(ctx) {
        if let Some(found) = re.find(&comment.body) {
            out.push(Finding::new(
                comment.start,
                comment.end,
                format!("{} marker", found.as_str()),
            ));
        }
    }
}

fn is_read_with_comments(path: &str) -> bool {
    let name = crate::lang::name_of(path).to_ascii_lowercase();
    matches!(
        name.as_str(),
        ".cspell.json"
            | ".mocharc.json"
            | ".oxfmtrc.json"
            | "asv.conf.json"
            | "bundleconfig.json"
            | "cspell.config.json"
            | "cspell.json"
            | "typedoc.json"
    ) || ["api-extractor", "appsettings", "tsconfig-"]
        .iter()
        .any(|start| name.starts_with(start))
}

pub(crate) fn syntax_rule(path: &str) -> Option<(&'static str, &'static str)> {
    match Lang::detect(path) {
        Lang::Json if !holds_json_lines(path) => Some(("json-syntax", "JSON")),
        Lang::Toml => Some(("toml-syntax", "TOML")),
        _ => None,
    }
}

fn holds_json_lines(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl"))
}

fn without_mark(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub(crate) fn json_syntax(ctx: &FileCtx<'_>, is_read_for_keys: bool, out: &mut Vec<Finding>) {
    if holds_json_lines(ctx.path) {
        return;
    }
    let text = without_mark(ctx.text);
    if ctx.lang == Lang::Jsonc || is_read_with_comments(ctx.path) {
        if let Some((at, why)) = mistake_beside_comments(ctx, text) {
            let offset = ctx.text.len() - text.len() + at;
            out.push(Finding::new(offset, offset, format!("invalid JSON: {why}")));
        }
        return;
    }
    if is_read_for_keys && ctx.is_clean_json() {
        return;
    }
    if let Err(error) = serde_json::from_str::<serde::de::IgnoredAny>(text) {
        let mark = ctx.text.len() - text.len();
        let offset = mark + offset_of(text, error.line(), error.column());
        out.push(Finding::new(
            offset,
            offset,
            format!("invalid JSON: {error}"),
        ));
    }
}

static HALF_OF_A_PAIR: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\\u[dD][89a-fA-F][0-9a-fA-F]{2}").ok());

fn mistake_beside_comments(ctx: &FileCtx<'_>, text: &str) -> Option<(usize, String)> {
    let may_be_empty = ctx.lang == Lang::Jsonc;
    let is_json5 = may_be_empty && holds_json5(ctx.path);
    let options = ParseOptions {
        allow_loose_object_property_names: is_json5,
        allow_missing_commas: false,
        allow_single_quoted_strings: is_json5,
        allow_hexadecimal_numbers: is_json5,
        allow_unary_plus_numbers: is_json5,
        allow_bare_decimal_point_numbers: is_json5 || !may_be_empty,
        allow_non_finite_numbers: is_json5 || !may_be_empty,
        allow_extended_string_escapes: is_json5 || !may_be_empty,
        ..Default::default()
    };
    let whole = HALF_OF_A_PAIR.as_ref();
    let whole = whole.map_or(Cow::Borrowed(text), |half| {
        half.replace_all(text, r"\u0041")
    });
    let error = match jsonc_parser::parse_to_value(&whole, &options) {
        Ok(None) if !may_be_empty => return Some((text.len(), "it holds no value".to_owned())),
        Ok(_) => return None,
        Err(error) => error,
    };
    if matches!(error.kind(), ParseErrorKind::NestingDepthExceeded)
        || is_json5 && crate::deep_json::from_str::<serde::de::IgnoredAny>(text).is_ok()
    {
        return None;
    }
    Some((error.range().start, error.kind().to_string()))
}

fn holds_json5(path: &str) -> bool {
    let name = crate::lang::name_of(path).to_ascii_lowercase();
    name == ".babelrc" || name.rsplit_once('.').is_some_and(|(_, end)| end == "json5")
}

pub(crate) fn json_duplicate_keys(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) -> Option<Finding> {
    if holds_json_lines(ctx.path) {
        return None;
    }
    if ctx.is_clean_json() {
        return None;
    }
    let text = without_mark(ctx.text);
    let mark = ctx.text.len() - text.len();
    let parsed =
        jsonc_parser::parse_to_ast(text, &CollectOptions::default(), &ParseOptions::default());
    let parsed = match parsed {
        Ok(parsed) => parsed,
        Err(error) => {
            let is_json5 = std::path::Path::new(ctx.path)
                .extension()
                .is_some_and(|end| end == "json5");
            let is_named_by_no_rule = ctx.lang == Lang::Jsonc && !is_json5;
            if !is_named_by_no_rule && serde_json::from_str::<serde::de::IgnoredAny>(text).is_err()
            {
                return None;
            }
            let at = mark + error.range().start;
            let why = format!("not checked for repeated keys: {}", error.kind());
            return Some(Finding::new(at, at, why));
        }
    };
    let lines = LazyCell::new(|| memchr::memchr_iter(b'\n', text.as_bytes()).collect::<Vec<_>>());
    let first = out.len();
    let mut open: Vec<JsonValue<'_>> = parsed.value.into_iter().collect();
    while let Some(value) = open.pop() {
        match value {
            JsonValue::Array(array) => open.extend(array.elements),
            JsonValue::Object(object) => {
                let mut seen = FxHashMap::default();
                for property in object.properties {
                    let range = property.name.range();
                    let key = property.name.into_string();
                    open.push(property.value);
                    if key == JSON_NOTE {
                        continue;
                    }
                    match seen.entry(key) {
                        Entry::Vacant(slot) => {
                            _ = slot.insert(range.start);
                        }
                        Entry::Occupied(slot) => out.push(Finding::new(
                            mark + range.start,
                            mark + range.end,
                            format!(
                                "the key {:?} is already on line {} of this object, and most programs read only the last one",
                                slot.key(),
                                lines.partition_point(|end| end < slot.get()) + 1
                            ),
                        )),
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(found) = out.get_mut(first..) {
        found.sort_unstable_by_key(|finding| finding.start);
    }
    None
}

static TAG_LINES: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?m)^[ \t]*(?:(?:\{\{.*?\}\}|\{%.*?%\})[ \t\r]*)+$").ok());
static TAG: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\{\{.*?\}\}|\{%.*?%\}").ok());
static DOUBLED_TABLE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"\{\{\s*(?:\}\}|(?:[\w.-]|"[^"\n]*"|'[^'\n]*')+\s*=[^=])"#).ok());

fn parses_without_tags(text: &str) -> bool {
    let (Some(lines), Some(tag)) = (TAG_LINES.as_ref(), TAG.as_ref()) else {
        return false;
    };
    let is_doubled = DOUBLED_TABLE.as_ref().is_some_and(|re| re.is_match(text));
    !is_doubled && tag.is_match(text) && {
        let rest = lines.replace_all(text, "");
        toml::from_str::<toml::Table>(&tag.replace_all(&rest, "0")).is_ok()
    }
}

pub(crate) fn toml_syntax(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if let Err(error) = toml::from_str::<toml::Table>(ctx.text) {
        if parses_without_tags(ctx.text) {
            return;
        }
        let offset = error.span().map_or(0, |span| span.start);
        let message = error.message().to_owned();
        out.push(Finding::new(
            offset,
            offset,
            format!("invalid TOML: {message}"),
        ));
    }
}

fn offset_of(text: &str, line: usize, column: usize) -> usize {
    let mut offset = 0;
    for (index, content) in text.split_inclusive('\n').enumerate() {
        if index + 1 == line {
            return offset + column.saturating_sub(1).min(content.len());
        }
        offset += content.len();
    }
    text.len()
}

#[cfg(test)]
mod before;

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{
        CATALOG, ENGINE_FAMILIES, FileCtx, Options, conflict_markers, debug_leftovers,
        final_newline, invisible_unicode, no_comments, no_em_dash, secrets, trailing_whitespace,
    };
    use crate::config::Config;
    use crate::diagnostic::{Finding, Severity};
    use crate::lang::Lang;
    use base64::Engine as _;

    fn run(
        path: &str,
        text: &str,
        check: impl Fn(&FileCtx<'_>, &mut Vec<Finding>),
    ) -> Vec<Finding> {
        let ctx = FileCtx::new(path, text, Lang::detect(path));
        let mut out = Vec::new();
        check(&ctx, &mut out);
        out
    }

    #[test]
    fn the_configuration_page_shows_how_to_turn_every_tool_off() {
        let page = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("site/src/pages/docs/configuration.astro");
        let text = std::fs::read_to_string(page).unwrap();
        for tool in ENGINE_FAMILIES {
            let setting = format!("<code>{tool} = \"off\"</code>");
            assert!(text.contains(&setting), "{setting}");
        }
    }

    #[test]
    fn every_invisible_character_is_found_among_others() {
        let all: Vec<char> = ('\0'..=char::MAX)
            .filter(|c| super::is_invisible(*c))
            .collect();
        assert_eq!(all.len(), 15, "{all:?}");
        for c in all {
            for text in [format!("a{c}b\n"), format!("\u{a9}\u{2028}{c}\u{ff01}\n")] {
                let found = run("a.txt", &text, invisible_unicode);
                assert_eq!(found.len(), 1, "{text:?}");
            }
        }
    }

    #[test]
    fn em_dash_is_found_and_fixed() {
        let found = run("a.md", "one \u{2014} two", no_em_dash);
        assert_eq!(found.len(), 1, "count");
        let fix = found.first().and_then(|f| f.fix.clone()).unwrap();
        assert_eq!(
            (fix.start, fix.end, fix.replacement.as_str()),
            (3, 8, ", "),
            "fix span"
        );
    }

    #[test]
    fn an_em_dash_is_fixed_between_words_of_its_own_line_or_comment() {
        for (text, want) in [
            ("a \u{2014} b", [true].as_slice()),
            ("a \u{2014}\nb", &[false]),
            ("a | \u{2014} b", &[false]),
            ("a (\u{2014}) b", &[false]),
            ("a \u{2014} \u{2014} b \u{2014}", &[true, true, false]),
            ("x <!-- \u{2014} --> \u{2014} y", &[false, true]),
            (
                "<!-- a \u{2014} b --> \u{2014} | <!-- \u{2014} c -->",
                &[true, false, false],
            ),
            ("<!-- a \u{2014} b --><!-- \u{2014} c -->", &[true, false]),
        ] {
            let fixed: Vec<bool> = run("a.md", text, no_em_dash)
                .iter()
                .map(|finding| finding.fix.is_some())
                .collect();
            assert_eq!(fixed, want, "{text}");
        }
    }

    #[test]
    fn comments_respect_directives() {
        let options = Options::from_config(&Config::default());
        let src =
            "// eslint-disable-next-line\n/*! MIT */\n// @ts-expect-error\nlet a = 1; // nope\n";
        let found = run("a.ts", src, |ctx, out| no_comments(ctx, &options, out));
        assert_eq!(found.len(), 1, "only the plain comment");
        let py = run("a.py", "import x  # noqa: F401\n# real\n", |ctx, out| {
            no_comments(ctx, &options, out);
        });
        assert_eq!(py.len(), 1, "python");
    }

    #[test]
    fn strict_reports_the_css_rules_that_biome_reports_by_default() {
        let by_biome = crate::biome_rules::RULES
            .iter()
            .filter(|rule| rule.recommended && rule.group != "nursery")
            .flat_map(|rule| rule.native.iter().copied())
            .filter(|id| id.starts_with("css-"));
        let in_strict = CATALOG
            .iter()
            .filter(|meta| meta.id.starts_with("css-") && meta.strict == Severity::Error)
            .map(|meta| meta.id);
        assert_eq!(
            in_strict.collect::<BTreeSet<_>>(),
            by_biome.collect::<BTreeSet<_>>()
        );
    }

    fn hex_key() -> String {
        "a1b2c3d4e".chars().cycle().take(37).collect()
    }

    fn web_token(claims: &str) -> String {
        let encode = |part: &str| super::URL_SAFE_NO_PAD.encode(part);
        let sign = encode(&"signed by nobody".repeat(3));
        [
            encode(r#"{"alg":"HS256","typ":"JWT"}"#),
            encode(claims),
            sign,
        ]
        .join(".")
    }

    #[test]
    fn open_web_tokens_and_words_behind_a_name_are_no_secrets() {
        for claims in [
            r#"{"sub":"1234567890","name":"John Doe","iat":1516239022}"#,
            r#"{"iss":"supabase-demo","role":"service_role","exp":1983812996}"#,
            r#"{"iss":"supabase","ref":"project","role":"anon"}"#,
            r#"{"message":"hello world"}"#,
            r#"{"iss":"https://issuer.example","aud":"shop","iat":1633046400}"#,
            r#"{"sub":"7","role":"admin","iat":1617726273,"exp":1617727273}"#,
        ] {
            let line = format!("token = \"{}\"", web_token(claims));
            assert!(run("a.ts", &line, secrets).is_empty(), "{claims}");
            assert_ne!(super::mask_secrets(&line), line, "{claims}");
        }
        let words = "your-cloudflare-api-token-belongs-in-here";
        for line in [
            format!("CLOUDFLARE_API_TOKEN={}", words.get(..40).unwrap()),
            "CLOUDFLARE_API_TOKEN=${{ secrets.CLOUDFLARE_API_TOKEN }}".to_owned(),
            "cloudflare_api_token = var.cloudflare_api_token".to_owned(),
            format!("CLOUDFLARE_ACCOUNT_ID={}", hex_key()),
            format!("uses: cloudflare/wrangler-action@{}", "a1b2".repeat(10)),
            [
                "eyJ",
                &"a1".repeat(20),
                ".eyJ",
                &"b2".repeat(20),
                ".",
                &"c3".repeat(20),
            ]
            .concat(),
        ] {
            assert!(run("a.yml", &line, secrets).is_empty(), "{line}");
        }
    }

    #[test]
    fn finds_secrets_markers_and_unicode() {
        assert_eq!(
            run(
                "a.env",
                &format!("AWS={}{}\n", "AKIA", "ABCDEFGHIJKLMNOP"),
                secrets
            )
            .len(),
            1,
            "aws"
        );
        assert_eq!(
            run(
                "a.ts",
                "<<<<<<< HEAD\na\n=======\nb\n>>>>>>> x\n",
                conflict_markers
            )
            .len(),
            2,
            "markers"
        );
        assert_eq!(
            run("a.ts", "let a\u{202E} = 1;\n", invisible_unicode).len(),
            1,
            "bidi"
        );
    }

    #[test]
    fn whitespace_and_debug() {
        assert_eq!(
            run("a.ts", "a  \nb\n", trailing_whitespace).len(),
            1,
            "trailing"
        );
        assert_eq!(run("a.ts", "a", final_newline).len(), 1, "newline");
        assert_eq!(run("a.ts", "a\n\n\n", final_newline).len(), 1, "extra");
        let options = Options::from_config(&Config::default());
        assert_eq!(
            run("a.ts", "console.log(1)\n", |c, o| debug_leftovers(
                c, &options, o
            ))
            .len(),
            1,
            "console"
        );
        assert_eq!(
            run("a.rs", &format!("let x = {}(1);\n", "dbg!"), |c, o| {
                debug_leftovers(c, &options, o);
            })
            .len(),
            1,
            "dbg"
        );
    }

    #[test]
    fn every_secret_of_a_line_is_masked_and_the_rest_is_shown() {
        let token = ["AKIA", &"ABCD".repeat(4)].concat();
        let header = ["-----BEGIN ", "PRIVATE KEY-----"].concat();
        let line = format!("é {token} é {header}{token} é-----END {token} é");
        let hidden = "*".repeat(16);
        let block = "*".repeat(header.len() - 4 + token.len() + 2);
        assert_eq!(
            super::mask_secrets(&line),
            format!("é AKIA{hidden} é ----{block}-----END AKIA{hidden} é")
        );
        let alone = format!("const key = '{header}'; ");
        assert_eq!(super::mask_secrets(&alone), alone);
    }

    #[test]
    fn every_kind_of_secret_marker_and_debug_call_is_found() {
        let long = "a1B2".repeat(20);
        let upper = "ABCD".repeat(4);
        let exact = |length: usize| long.get(..length).unwrap().to_owned();
        let samples = [
            ["AKIA", &upper].concat(),
            ["ASIA", &upper].concat(),
            ["ghp_", &exact(36)].concat(),
            ["gho_", &exact(36)].concat(),
            ["ghu_", &exact(36)].concat(),
            ["ghs_", &exact(36)].concat(),
            ["ghr_", &exact(36)].concat(),
            ["github_pat_", &long].concat(),
            ["glpat-", &exact(20)].concat(),
            ["xoxa-", &exact(12)].concat(),
            ["xoxb-", &exact(12)].concat(),
            ["xoxp-", &exact(12)].concat(),
            ["xoxo-", &exact(12)].concat(),
            ["xoxs-", &exact(12)].concat(),
            ["xoxr-", &exact(12)].concat(),
            ["sk_live_", &exact(24)].concat(),
            ["rk_live_", &exact(24)].concat(),
            ["sk-ant-api03-", &exact(44)].concat(),
            ["sk-ant-admin01-", &exact(44)].concat(),
            ["sk-proj-", &exact(44)].concat(),
            ["sk-svcacct-", &exact(44)].concat(),
            ["sk-admin-", &exact(44)].concat(),
            ["AIza", &exact(35)].concat(),
            ["npm_", &exact(36)].concat(),
            ["cfk_", &exact(48)].concat(),
            ["cfut_", &exact(48)].concat(),
            ["cfat_", &exact(48)].concat(),
            ["v1.0-", &"a1".repeat(12), "-", &"b2".repeat(73)].concat(),
            ["CLOUDFLARE_API_TOKEN=", &exact(40)].concat(),
            ["cloudflareGlobalApiKey: '", &hex_key(), "'"].concat(),
            ["CF_API_KEY=", &hex_key()].concat(),
            web_token(r#"{"sub":"user-7","role":"admin"}"#),
            ["-----BEGIN ", "PRIVATE KEY-----", &long].concat(),
            ["-----BEGIN RSA ", "PRIVATE KEY-----", &long].concat(),
            ["-----BEGIN PGP ", "PRIVATE KEY BLOCK-----", &long].concat(),
        ];
        for sample in &samples {
            let line = format!("key = {sample} end");
            assert_eq!(run("a.txt", &line, secrets).len(), 1, "{sample}");
            assert_ne!(super::mask_secrets(&line), line, "{sample}");
        }
        for pattern in super::SECRETS.iter().filter_map(super::Secret::regex) {
            assert!(
                samples.iter().any(|sample| pattern.is_match(sample)),
                "{pattern} has no sample"
            );
        }
        for marker in ["<<<<<<<", "<<<<<<< a", ">>>>>>> b", "||||||| c"] {
            let text = format!("x\r\n{marker}\r\ny");
            assert_eq!(run("a.txt", &text, conflict_markers).len(), 1, "{marker}");
        }
        for (path, call) in [
            ("a.js", "console.log(1)"),
            ("a.js", "console.debug (1)"),
            ("a.tsx", "console.trace(1)"),
            ("a.ts", "console.dir(1)"),
            ("a.js", "  debugger;"),
            ("a.py", "breakpoint()"),
            ("a.py", "pdb.set_trace()"),
            ("a.py", "import pdb"),
            ("a.py", "import ipdb"),
            ("a.rs", "dbg!(1)"),
            ("a.rb", "binding.pry"),
            ("a.rb", "binding.irb"),
            ("a.rb", "byebug"),
        ] {
            assert_eq!(debug_columns(path, call).len(), 1, "{call}");
        }
    }

    #[test]
    fn trailing_whitespace_is_found_on_every_kind_of_line() {
        let parts = ["a", " ", "\t", "\r", "\n", "\r\n", "\u{e4}", "\u{a0}"];
        for number in 0..8_usize.pow(5) {
            let text: String = (0..5)
                .map(|at| parts[number.wrapping_shr(3 * at) & 7])
                .collect();
            let mut wanted = Vec::new();
            let mut offset = 0;
            for line in text.split_inclusive('\n') {
                let content = line.trim_end_matches(['\n', '\r']);
                let kept = content.trim_end_matches([' ', '\t', '\r']);
                let blank = content.get(kept.len()..).unwrap().find([' ', '\t']);
                if let Some(blank) = blank {
                    wanted.push((offset + kept.len() + blank, offset + content.len()));
                }
                offset += line.len();
            }
            let found: Vec<(usize, usize)> = run("a.txt", &text, trailing_whitespace)
                .iter()
                .map(|found| (found.start, found.end))
                .collect();
            assert_eq!(found, wanted, "{text:?}");
        }
    }

    fn debug_columns(path: &str, text: &str) -> Vec<usize> {
        let options = Options::from_config(&Config::default());
        run(path, text, |c, o| debug_leftovers(c, &options, o))
            .into_iter()
            .map(|finding| finding.start)
            .collect()
    }

    #[test]
    fn debug_text_inside_strings_is_not_a_leftover() {
        let own_line = "const s = `\nconsole.log(1)\n`;\nconst q = '\\\nconsole.log(2)';\n";
        assert!(debug_columns("a.js", own_line).is_empty(), "own line");
        let inline = "const t = \"console.log(1)\";\nconst u = `x console.log(2)`;\n";
        assert!(debug_columns("a.ts", inline).is_empty(), "inline");
        let debugger = "const v = `\ndebugger;\n`;\n";
        assert!(debug_columns("a.js", debugger).is_empty(), "debugger");
    }

    #[test]
    fn debug_calls_next_to_strings_are_found() {
        let beside = "foo(\"console.log(\", console.log(3));\n";
        assert_eq!(debug_columns("a.js", beside), vec![20], "beside");
        let interpolated = "const w = `a ${console.log(4)} console.log(5)`;\n";
        assert_eq!(
            debug_columns("a.ts", interpolated),
            vec![15],
            "interpolated"
        );
        let vue = "<script setup>\nconst x = 'console.log(1)'; console.log(x)\n</script>\n";
        assert_eq!(debug_columns("a.vue", vue), vec![43], "vue");
        let regex = "s.replace(/(\"v\"\\s*)\"[^\"]*\"/, `$1\"x\"`);\nconsole.log(s);\n";
        assert_eq!(debug_columns("a.mjs", regex), vec![39], "after a regex");
        let rust = format!("let s = \"{0}(x)\"; {0}(s);\n", "dbg!");
        assert_eq!(debug_columns("a.rs", &rust), vec![19], "rust");
    }
}
