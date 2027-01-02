mod aligned;
#[cfg(feature = "js")]
mod astro;
#[cfg(feature = "js")]
mod astro_exports;
#[cfg(feature = "js")]
mod biome;
mod biome_extends;
#[cfg(any(feature = "js", feature = "markup"))]
mod block;
#[cfg(feature = "js")]
mod component;
pub(crate) mod depth;
pub(crate) mod discover;
mod editorconfig;
#[cfg(feature = "js")]
mod erb;
mod external_cache;
#[cfg(feature = "markup")]
mod handlebars;
#[cfg(feature = "js")]
mod liquid_code;
#[cfg(feature = "js")]
mod markdown_lines;
#[cfg(feature = "markup")]
mod markup;
#[cfg(feature = "js")]
mod markup_scan;
#[cfg(feature = "js")]
mod mdx;
mod node_config;
pub(crate) mod options;
#[cfg(feature = "js")]
mod oxc;
#[cfg(feature = "python")]
mod python;
mod range;
#[cfg(feature = "js")]
mod same_js;
#[cfg(feature = "js")]
mod server_tags;
mod settings_last;
#[cfg(feature = "js")]
mod shortcodes;
mod sort_order;
pub(crate) mod stable;
#[cfg(feature = "js")]
mod static_config;
#[cfg(feature = "js")]
mod template;
#[cfg(feature = "js")]
mod vite_plus;

use std::cell::{Cell, LazyCell, RefCell};
use std::collections::{BTreeSet, HashSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
#[cfg(feature = "js")]
use oxc_formatter_htmlish::HtmlishVariant;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use self::discover::ConfigError;
pub(crate) use self::discover::{
    BIOME_FILES, Discovery, Group, OXFMT_FILES, PRETTIER_FILES, Resolver, biome_settings,
    biome_with_notes, deep_merge, ignore_files, is_formatter_config, prettier_value,
    python_turned_off, size_of,
};
use self::external_cache::Found;
#[cfg(feature = "js")]
pub(crate) use self::mdx::place_panic_hook;
#[cfg(feature = "js")]
use self::options::AstroCompressHtml;
pub(crate) use self::options::{
    EndOfLine, FmtOptions, Options, PRETTIER_KEYS, Parser, Style, unread_plugins,
};
#[cfg(feature = "js")]
use self::oxc::verbatim_lines;
pub(crate) use self::range::Span;
use self::range::{Printer, Yaml, formatted_part};
pub(crate) use self::stable::{Left, unchecked as unchecked_text};
use self::stable::{Passes, Settled};
#[cfg(feature = "js")]
pub(crate) use self::vite_plus::config as vite_plus_config;
use crate::cache::{Lookup, Pending};
use crate::engine::{self, Request};
use crate::keep::{Included, Keep};
use crate::script::ScriptKind;
use crate::skipped::{PARTLY_PARSED, POSTCSS_ONLY, Skipped};

#[cfg(not(feature = "js"))]
pub(crate) const fn vite_plus_config(_: &Path, _: &str) -> Option<PathBuf> {
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    #[cfg(feature = "python")]
    Python,
    #[cfg(feature = "js")]
    Oxc(oxc::Language),
    #[cfg(feature = "markup")]
    Svelte,
    #[cfg(feature = "markup")]
    Handlebars,
    External(crate::tools::Formatter),
}

#[cfg(feature = "js")]
fn is_component(name: &str) -> bool {
    matches!(extension(name).as_str(), "vue" | "astro") || name.ends_with(".component.html")
}

pub(crate) fn extension(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.rsplit_once('.')
        .map_or_default(|(_, ext)| ext.to_ascii_lowercase())
}

const EXCLUDED_NAMES: &[&str] = &[
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "deno.lock",
    "composer.lock",
    "Pipfile.lock",
    "flake.lock",
    "Cargo.lock",
    "poetry.lock",
    "uv.lock",
    "pdm.lock",
];

const RUBY: Kind = Kind::External(crate::tools::Formatter::Rubocop);

impl Kind {
    pub(crate) fn detect(rel: &str) -> Option<Self> {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        if EXCLUDED_NAMES.contains(&name) {
            return None;
        }
        if let Some(formatter) = crate::tools::formatter(name) {
            return Some(Self::External(formatter));
        }
        let ext = extension(name);
        #[cfg(feature = "python")]
        if matches!(ext.as_str(), "py" | "pyi") {
            return Some(Self::Python);
        }
        #[cfg(feature = "markup")]
        if ext == "svelte" {
            return Some(Self::Svelte);
        }
        #[cfg(feature = "markup")]
        if matches!(ext.as_str(), "hbs" | "handlebars") {
            return Some(Self::Handlebars);
        }
        #[cfg(feature = "js")]
        if let Some(language) = web_language(name, &ext) {
            return Some(Self::Oxc(language));
        }
        None
    }

    pub(crate) fn of_file(path: &Path, rel: &str) -> Option<Self> {
        Self::detect(rel).or_else(|| Self::of_script(crate::script::of_target(path)?))
    }

    pub(crate) fn of_text(rel: &str, text: &str) -> Option<Self> {
        Self::detect(rel).or_else(|| Self::of_script(crate::script::of_text(rel, text)?))
    }

    fn of_script(script: ScriptKind) -> Option<Self> {
        match script {
            ScriptKind::Shell => Some(Self::External(crate::tools::Formatter::Shfmt)),
            ScriptKind::Ruby => Some(RUBY),
            #[cfg(feature = "python")]
            ScriptKind::Python => Some(Self::Python),
            #[cfg(feature = "js")]
            ScriptKind::JavaScript => web_language("a.js", "js").map(Self::Oxc),
            #[cfg(feature = "php")]
            ScriptKind::Php => Some(Self::External(crate::tools::Formatter::Mago)),
            #[cfg(not(all(feature = "python", feature = "js", feature = "php")))]
            _ => None,
        }
    }

    fn with_parser(self, parser: Option<Parser>) -> Result<Self, Parser> {
        match (self, parser) {
            (kind, None) => Ok(kind),
            #[cfg(all(feature = "js", feature = "markup"))]
            (Self::Oxc(_), Some(Parser::Glimmer)) => Ok(Self::Handlebars),
            #[cfg(all(feature = "js", feature = "markup"))]
            (Self::Handlebars, Some(parser)) if parser != Parser::Glimmer => {
                parsed_language(self, parser).map(Self::Oxc)
            }
            #[cfg(feature = "js")]
            (Self::Oxc(_), Some(parser)) => parsed_language(self, parser).map(Self::Oxc),
            (kind, Some(_)) => Ok(kind),
        }
    }

    const fn native(self) -> bool {
        match self {
            #[cfg(feature = "python")]
            Self::Python => false,
            _ => true,
        }
    }

    const fn engine(self) -> &'static str {
        match self {
            Self::External(tool) => tool.name(),
            _ => match self.group() {
                Group::Script => "the JavaScript formatter",
                Group::Json => "the JSON formatter",
                Group::Css => "the CSS formatter",
                Group::Yaml => "the YAML formatter",
                Group::Toml => "the TOML formatter",
                Group::Graphql => "the GraphQL formatter",
                Group::Markdown => "the Markdown formatter",
                Group::Html => "the HTML formatter",
                Group::Svelte => "the Svelte formatter",
                Group::Handlebars => "the Handlebars formatter",
                Group::Python => "ruff format",
                Group::External => "the formatter",
            },
        }
    }

    pub(crate) const fn group(self) -> Group {
        match self {
            #[cfg(feature = "python")]
            Self::Python => Group::Python,
            #[cfg(feature = "markup")]
            Self::Svelte => Group::Svelte,
            #[cfg(feature = "markup")]
            Self::Handlebars => Group::Handlebars,
            Self::External(_) => Group::External,
            #[cfg(feature = "js")]
            Self::Oxc(language) => match language {
                oxc::Language::Js(_) => Group::Script,
                oxc::Language::Json(_) => Group::Json,
                oxc::Language::Css(_) => Group::Css,
                oxc::Language::Yaml => Group::Yaml,
                oxc::Language::Markdown | oxc::Language::Mdx => Group::Markdown,
                oxc::Language::Toml => Group::Toml,
                oxc::Language::Graphql => Group::Graphql,
                oxc::Language::Html(_) => Group::Html,
            },
        }
    }
}

#[cfg(feature = "js")]
const fn parsed_language(kind: Kind, parser: Parser) -> Result<oxc::Language, Parser> {
    use oxc_formatter::SourceType;
    use oxc_formatter_css::CssVariant;
    use oxc_formatter_htmlish::HtmlishVariant;
    use oxc_formatter_json::JsonVariant;

    use self::oxc::Language;

    let current = match kind {
        Kind::Oxc(language) => Some(language),
        _ => None,
    };
    Ok(match (parser, current) {
        (Parser::Babel | Parser::Typescript, Some(language @ Language::Js(_)))
        | (
            Parser::Html,
            Some(language @ Language::Html(HtmlishVariant::Html | HtmlishVariant::Xhtml)),
        ) => language,
        (Parser::Babel, _) => Language::Js(SourceType::jsx()),
        (Parser::Typescript, _) => Language::Js(SourceType::ts()),
        (Parser::Json, _) => Language::Json(JsonVariant::Json),
        (Parser::Json5, _) => Language::Json(JsonVariant::Json5),
        (Parser::Jsonc, _) => Language::Json(JsonVariant::Jsonc),
        (Parser::JsonStringify, _) => Language::Json(JsonVariant::JsonStringify),
        (Parser::Css, _) => Language::Css(CssVariant::Css),
        (Parser::Scss, _) => Language::Css(CssVariant::Scss),
        (Parser::Less, _) => Language::Css(CssVariant::Less),
        (Parser::Markdown, _) => Language::Markdown,
        (Parser::Mdx, _) => Language::Mdx,
        (Parser::Yaml, _) => Language::Yaml,
        (Parser::Graphql, _) => Language::Graphql,
        (Parser::Html, _) => Language::Html(HtmlishVariant::Html),
        (Parser::Vue, _) => Language::Html(HtmlishVariant::Vue),
        (Parser::Angular, _) => Language::Html(HtmlishVariant::Angular),
        (Parser::Astro, _) => Language::Html(HtmlishVariant::Astro),
        (Parser::Lwc | Parser::Glimmer | Parser::Svelte, _) => return Err(parser),
    })
}

#[cfg(feature = "js")]
fn web_language(name: &str, ext: &str) -> Option<oxc::Language> {
    use oxc_formatter::SourceType;
    use oxc_formatter_css::CssVariant;
    use oxc_formatter_htmlish::HtmlishVariant;
    use oxc_formatter_json::JsonVariant;

    use self::oxc::Language;

    Some(match ext {
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" => {
            Language::Js(SourceType::from_path(name).ok()?)
        }
        "es" | "es6" | "jsm" | "wxs" => Language::Js(SourceType::from_extension("js").ok()?),
        "toml" => Language::Toml,
        "graphql" | "gql" | "graphqls" => Language::Graphql,
        _ if name == "Pipfile" => Language::Toml,
        _ if matches!(name, "package.json" | "composer.json") => {
            Language::Json(JsonVariant::JsonStringify)
        }
        "json" | "4dform" | "4dproject" | "avsc" | "geojson" | "gltf" | "har"
        | "json-tmlanguage" | "mcmeta" | "tfstate" | "topojson" | "webapp" | "webmanifest"
        | "yyp" => Language::Json(JsonVariant::Json),
        "importmap" => Language::Json(JsonVariant::JsonStringify),
        _ if matches!(
            name,
            ".all-contributorsrc"
                | ".arcconfig"
                | ".c8rc"
                | ".htmlhintrc"
                | ".imgbotconfig"
                | ".nycrc"
                | ".tern-config"
                | ".tern-project"
                | ".watchmanconfig"
                | ".babelrc"
                | ".jscsrc"
                | ".jshintrc"
                | ".jslintrc"
                | ".swcrc"
        ) =>
        {
            Language::Json(JsonVariant::Json)
        }
        "jsonc" | "code-snippets" | "code-workspace" | "sublime-settings" | "sublime-project" => {
            Language::Json(JsonVariant::Jsonc)
        }
        "json5" => Language::Json(JsonVariant::Json5),
        "css" | "wxss" | "pcss" | "postcss" => Language::Css(CssVariant::Css),
        "scss" => Language::Css(CssVariant::Scss),
        "less" => Language::Css(CssVariant::Less),
        "yml" | "yaml" | "mir" | "reek" | "rviz" | "sublime-syntax" => Language::Yaml,
        _ if matches!(
            name,
            ".clang-format"
                | ".clang-tidy"
                | ".clangd"
                | ".gemrc"
                | ".releaserc"
                | "CITATION.cff"
                | "glide.lock"
                | ".prettierrc"
                | ".stylelintrc"
                | ".lintstagedrc"
        ) =>
        {
            Language::Yaml
        }
        "md" | "markdown" | "livemd" | "mdown" | "mdwn" | "mkd" | "mkdn" | "mkdown" | "ronn"
        | "workbook" => Language::Markdown,
        "mdx" => Language::Mdx,
        "html" if name.ends_with(".component.html") => Language::Html(HtmlishVariant::Angular),
        "html" | "htm" | "hta" => Language::Html(HtmlishVariant::Html),
        "xhtml" | "xht" => Language::Html(HtmlishVariant::Xhtml),
        "vue" => Language::Html(HtmlishVariant::Vue),
        "astro" => Language::Html(HtmlishVariant::Astro),
        _ => return None,
    })
}

const MAX_THREADS: usize = 64;

static ASKED_THREADS: OnceLock<usize> = OnceLock::new();

#[cfg(feature = "js")]
pub(crate) fn use_threads(threads: usize) {
    _ = ASKED_THREADS.set(threads);
}

fn worker_threads(flag: Option<usize>, environment: Option<String>) -> usize {
    flag.or_else(|| environment?.parse().ok())
        .filter(|&threads| threads > 0)
        .unwrap_or_else(|| {
            std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
        })
        .min(MAX_THREADS)
}

pub(crate) fn thread_count() -> usize {
    static THREADS: LazyLock<usize> = LazyLock::new(|| {
        let flag = ASKED_THREADS.get().copied();
        worker_threads(flag, std::env::var("RAYON_NUM_THREADS").ok())
    });
    *THREADS
}

static WORKERS: LazyLock<Result<rayon::ThreadPool, String>> = LazyLock::new(|| {
    rasp_write::expect(rasp_write::Work::Format);
    let beside = rasp_write::stack::SMALLEST;
    rasp_write::stack::start_that_fit(thread_count(), beside, |threads, stack| {
        rasp_write::stack::probe(threads, stack)?;
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .stack_size(stack)
            .build()
            .map_err(std::io::Error::other)
    })
    .map_err(|error| error.to_string())
});

pub(crate) fn on_large_stacks<T: Send>(work: impl FnOnce() -> T + Send) -> Result<T> {
    match &*WORKERS {
        Ok(pool) => Ok(pool.install(work)),
        Err(error) => Err(no_large_stacks(error)),
    }
}

pub(crate) fn no_large_stacks(error: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "cannot start a thread with a {} MiB stack: {error}",
        rasp_write::stack::TIGHT >> 20
    )
}

pub(crate) fn on_large_stack<T: Send>(work: impl FnOnce() -> T + Send) -> Result<T> {
    rasp_write::stack::run(rasp_crash::carried(work)).with_context(|| {
        format!(
            "cannot start a formatter thread with a {} MiB stack",
            rasp_write::stack::TIGHT >> 20
        )
    })
}

fn depth_syntax(kind: Kind, path: &Path) -> Option<depth::Syntax> {
    let ext = extension(&path.to_string_lossy());
    Some(match kind.group() {
        Group::Script => depth::Syntax::Script {
            jsx: !matches!(ext.as_str(), "ts" | "mts" | "cts"),
        },
        Group::Json => depth::Syntax::Script { jsx: false },
        Group::Css => depth::Syntax::Css,
        Group::Yaml => depth::Syntax::Yaml,
        Group::Toml => depth::Syntax::Toml,
        Group::Graphql => depth::Syntax::Graphql,
        Group::Markdown if is_mdx(kind) => depth::Syntax::Mdx,
        Group::Markdown => depth::Syntax::Markdown,
        Group::Html if ext == "astro" => depth::Syntax::Astro,
        Group::Html if ext == "vue" => depth::Syntax::Vue,
        Group::Html => depth::Syntax::Markup {
            expressions: !matches!(ext.as_str(), "html" | "htm" | "hta" | "xhtml" | "xht"),
        },
        Group::Svelte => depth::Syntax::Markup { expressions: true },
        Group::Python => depth::Syntax::Python,
        Group::Handlebars | Group::External => return None,
    })
}

const fn is_mdx(kind: Kind) -> bool {
    #[cfg(feature = "js")]
    {
        matches!(kind, Kind::Oxc(oxc::Language::Mdx))
    }
    #[cfg(not(feature = "js"))]
    {
        let _ = kind;
        false
    }
}

const fn ignores_require_pragma(kind: Kind) -> bool {
    #[cfg(feature = "markup")]
    if matches!(kind, Kind::Handlebars) {
        return true;
    }
    #[cfg(feature = "js")]
    {
        matches!(
            kind,
            Kind::Oxc(oxc::Language::Json(oxc_formatter_json::JsonVariant::Json))
        )
    }
    #[cfg(not(feature = "js"))]
    {
        let _ = kind;
        false
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Kept {
    #[default]
    Nothing,
    Page,
    Part(&'static str),
    #[cfg(feature = "js")]
    Comments,
}

impl Kept {
    const fn whole_file(self) -> Option<&'static str> {
        match self {
            Self::Nothing | Self::Part(_) => None,
            Self::Page => Some(TEMPLATE),
            #[cfg(feature = "js")]
            Self::Comments => Some(ONLY_COMMENTS),
        }
    }
}

const TEMPLATE: &str = "holds template code that a new layout could break";
#[cfg(feature = "js")]
const ONLY_COMMENTS: &str = "holds only comments";

pub(crate) fn is_partly_formatted(file: &Skipped) -> bool {
    keeps_a_part(&file.reason)
}

fn keeps_a_part(reason: &str) -> bool {
    [PARTLY_PARSED, POSTCSS_ONLY].contains(&reason)
}

fn partly_formatted(path: &str, reason: &str) -> String {
    format!("{path} {reason}, so that code stays as written")
}

#[cfg(test)]
pub(crate) fn format_text(
    path: &Path,
    kind: Kind,
    text: &str,
    options: &Options,
) -> Result<String> {
    format_or_leave(path, kind, text, options, &Cell::default())
}

fn format_or_leave(
    path: &Path,
    kind: Kind,
    text: &str,
    options: &Options,
    kept: &Cell<Kept>,
) -> Result<String> {
    #[cfg(not(any(feature = "js", feature = "markup")))]
    let _ = kept;
    if text.is_empty() {
        return format_kind(path, kind, text, options, kept);
    }
    if options.require_pragma == Some(true)
        && !ignores_require_pragma(kind)
        && !has_pragma(kind, text)
    {
        return LeftAlone::because(crate::skipped::NO_PRAGMA);
    }
    if is_xml(path, text) {
        return LeftAlone::because(crate::skipped::XML);
    }
    if is_machine_description(path, text) {
        return LeftAlone::because(crate::skipped::MACHINE_DESCRIPTION);
    }
    let most = crate::nesting::fmt_levels();
    if depth_syntax(kind, path).is_some_and(|syntax| {
        depth::is_too_deep(text, syntax, most)
            || !matches!(kind.group(), Group::Json)
                && matches!(syntax, depth::Syntax::Script { jsx }
                    if crate::nesting::overflows_the_formatter(text.as_bytes(), jsx))
    }) {
        bail!("{}, too deep to format", crate::nesting::fmt_reason());
    }
    #[cfg(feature = "js")]
    if options.only_the_script == Some(true) {
        return component::format(path, options, text);
    }
    format_kind(path, kind, text, options, kept)
}

fn format_kind(
    path: &Path,
    kind: Kind,
    text: &str,
    options: &Options,
    kept: &Cell<Kept>,
) -> Result<String> {
    #[cfg(not(any(feature = "js", feature = "markup")))]
    let _ = kept;
    match kind {
        #[cfg(feature = "python")]
        Kind::Python => python::format(path, text, options),
        #[cfg(feature = "js")]
        Kind::Oxc(language) => {
            let name = path.to_string_lossy();
            let group = kind.group();
            let leave = || {
                kept.set(Kept::Page);
                text.to_owned()
            };
            let page = match language {
                oxc::Language::Html(variant) if is_component(&name) => Some(variant),
                oxc::Language::Html(_) => Some(HtmlishVariant::Html),
                _ => None,
            };
            if page.is_some_and(|page| server_tags::has_in(page, text)) {
                let format = |text: &str| oxc::format(options, language, text);
                let formatted = match language {
                    oxc::Language::Html(variant) => server_tags::format(variant, text, format),
                    _ => None,
                };
                return Ok(formatted.unwrap_or_else(leave));
            }
            if options.biome == Some(true) && biome::handles(group, &extension(&name)) {
                return biome::format(&name, group, options, text);
            }
            if matches!(language, oxc::Language::Graphql) && holds_only_comments(text) {
                kept.set(Kept::Comments);
                return Ok(text.to_owned());
            }
            if matches!(language, oxc::Language::Yaml)
                && let Some(json) = json_in_yaml_config(path, options, text)
            {
                return Ok(json);
            }
            let format = |text: &str| oxc::format(options, language, text);
            match language {
                oxc::Language::Html(variant @ (HtmlishVariant::Html | HtmlishVariant::Xhtml)) => {
                    template::format_html(&name, text, format).map(|formatted| {
                        formatted
                            .filter(|formatted| !server_tags::is_cms_page(variant, formatted))
                            .unwrap_or_else(leave)
                    })
                }
                oxc::Language::Html(HtmlishVariant::Astro)
                    if options
                        .astro_compress_html
                        .is_some_and(|mode| mode != AstroCompressHtml::Jsx) =>
                {
                    format(text).map(|formatted| astro_exports::keep_whole(text, formatted))
                }
                oxc::Language::Html(_) => format(text).map(|formatted| {
                    if page.is_some_and(|page| server_tags::is_cms_page(page, &formatted)) {
                        leave()
                    } else {
                        formatted
                    }
                }),
                oxc::Language::Markdown => liquid_code::format_markdown(text, format),
                oxc::Language::Yaml => erb::format_yaml(text, format),
                _ => format(text),
            }
        }
        Kind::External(_) => bail!("{} needs the project formatter settings", path.display()),
        #[cfg(feature = "markup")]
        Kind::Svelte => {
            let _ = path;
            markup::format_svelte(text, options, &|reason| {
                if kept.get() != Kept::Part(PARTLY_PARSED) {
                    kept.set(Kept::Part(reason));
                }
            })
        }
        #[cfg(feature = "markup")]
        Kind::Handlebars => {
            let _ = path;
            handlebars::format_handlebars(text, options, &|| {
                kept.set(Kept::Part(PARTLY_PARSED));
            })
        }
    }
}

#[cfg(feature = "js")]
fn holds_only_comments(text: &str) -> bool {
    let mut lines = text
        .trim_start_matches('\u{feff}')
        .split(['\n', '\r'])
        .map(|line| line.trim_matches([' ', '\t']))
        .filter(|line| !line.is_empty())
        .peekable();
    lines.peek().is_some() && lines.all(|line| line.starts_with('#'))
}

fn is_machine_description(path: &Path, text: &str) -> bool {
    path.extension().is_some_and(|ext| ext == "md")
        && [";", "/*", "(define_"]
            .iter()
            .any(|start| text.trim_start().starts_with(start))
        && text.lines().any(|line| line.starts_with("(define_"))
}

fn is_xml(path: &Path, text: &str) -> bool {
    let starts: &[&str] = match path.extension().and_then(|ext| ext.to_str()) {
        Some("ts") => &[
            "<?xml",
            "<!DOCTYPE TS",
            "<TS version=",
            "<TS language=",
            "<TS sourcelanguage=",
        ],
        Some("tsx") => &["<?xml"],
        _ => &[],
    };
    starts.iter().any(|start| text.starts_with(start))
}

#[cfg(feature = "js")]
fn json_in_yaml_config(path: &Path, options: &Options, text: &str) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    if !matches!(name, ".prettierrc" | ".stylelintrc" | ".lintstagedrc") {
        return None;
    }
    oxc::format(
        options,
        oxc::Language::Json(oxc_formatter_json::JsonVariant::Json),
        text,
    )
    .ok()
}

fn has_pragma(kind: Kind, text: &str) -> bool {
    #[cfg(feature = "js")]
    if matches!(kind, Kind::Oxc(oxc::Language::Mdx)) {
        return mdx::has_pragma(text);
    }
    #[cfg(not(feature = "js"))]
    let _ = kind;
    let head = text.trim_start();
    let end = head
        .find("*/")
        .or_else(|| head.find("-->"))
        .unwrap_or_else(|| head.len().min(512));
    let block = head.get(..end).unwrap_or(head);
    let leading_comment = head.starts_with("/*")
        || head.starts_with("//")
        || head.starts_with('#')
        || head.starts_with("<!--");
    leading_comment && (block.contains("@format") || block.contains("@prettier"))
}

#[derive(Debug)]
pub(crate) struct Changed {
    pub(crate) path: String,
    pub(crate) added: usize,
    pub(crate) removed: usize,
    pub(crate) diff: Option<String>,
    pub(crate) kept: Option<&'static str>,
}

#[derive(Debug)]
pub(crate) struct Failed {
    pub(crate) path: String,
    pub(crate) message: String,
    pub(crate) missing: Option<(engine::Problem, &'static str)>,
    pub(crate) unread: bool,
}

impl Failed {
    pub(crate) fn after_the_path(&self, gap: &'static str) -> (&'static str, &str) {
        self.message
            .strip_prefix(&self.path)
            .filter(|rest| rest.starts_with(':'))
            .map_or((gap, &self.message), |rest| ("", rest))
    }

    pub(crate) fn reason(&self) -> &str {
        let (_, reason) = self.after_the_path("");
        reason.strip_prefix(':').unwrap_or(reason)
    }

    fn unsaved(path: &str, error: &std::io::Error) -> Self {
        Self {
            path: path.to_owned(),
            message: error.to_string(),
            missing: None,
            unread: false,
        }
    }

    fn external(path: &str, error: &anyhow::Error) -> Self {
        Self {
            path: path.to_owned(),
            message: problem(error),
            missing: error
                .downcast_ref::<crate::tools::managed::NotInstalled>()
                .map(|missing| (engine::Problem::NotInstalled, missing.tool)),
            unread: false,
        }
    }
}

pub(crate) fn problem(error: &anyhow::Error) -> String {
    error.downcast_ref::<crate::child::Stopped>().map_or_else(
        || format!("{error:#}"),
        |stopped| {
            if stopped.is_too_deep() {
                return stopped.to_string();
            }
            format!("{stopped}; raise `[limits]` in rasp.toml if it needs more")
        },
    )
}

#[derive(Debug)]
pub(crate) struct LeftAlone(String);

impl LeftAlone {
    pub(crate) fn new(reason: impl Into<String>) -> Self {
        Self(reason.into())
    }

    pub(crate) fn because<T>(reason: &str) -> Result<T> {
        Err(Self::new(reason).into())
    }

    fn settled(error: anyhow::Error) -> Result<Settled> {
        error
            .downcast::<Self>()
            .map(|Self(reason)| Settled::LeftAlone(reason))
    }
}

impl std::fmt::Display for LeftAlone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LeftAlone {}

#[derive(Debug, Default)]
pub(crate) struct Report {
    pub(crate) changed: Vec<Changed>,
    pub(crate) failed: Vec<Failed>,
    pub(crate) more_failed: usize,
    pub(crate) broken_configs: usize,
    pub(crate) skipped: Vec<Skipped>,
    pub(crate) files: usize,
    pub(crate) duration: Duration,
    pub(crate) notes: Vec<String>,
    pub(crate) sources: Vec<(String, String)>,
}

impl Report {
    pub(crate) const fn has_summary(&self) -> bool {
        self.files > 0 || !self.skipped.is_empty() || !self.failed.is_empty()
    }

    fn add(&mut self, root: &Path, outcome: FileOutcome, broken: &mut BTreeSet<PathBuf>) {
        match outcome {
            FileOutcome::Ignored => return,
            FileOutcome::Skipped(skipped) => {
                self.skipped.push(skipped);
                return;
            }
            FileOutcome::Partly(outcome, skipped) => {
                self.notes
                    .push(partly_formatted(&skipped.path, &skipped.reason));
                self.skipped.push(skipped);
                return self.add(root, *outcome, broken);
            }
            FileOutcome::Unfinished(outcome, failed) => {
                self.failed.push(failed);
                return self.add(root, *outcome, broken);
            }
            FileOutcome::Clean | FileOutcome::Kept => {}
            FileOutcome::Changed(changed) => self.changed.push(changed),
            FileOutcome::Failed(failed) => self.failed.push(failed),
            FileOutcome::Config(config) => {
                if broken.insert(config.path.clone()) {
                    self.broken_configs += 1;
                    self.failed.push(Failed {
                        path: engine::relative(root, &config.path),
                        message: config.reason,
                        missing: None,
                        unread: false,
                    });
                } else {
                    self.more_failed += 1;
                }
            }
        }
        self.files += 1;
    }

    fn gather(
        &mut self,
        root: &Path,
        resolver: &Resolver,
        outcomes: impl Iterator<Item = (FileOutcome, Option<(String, String)>)>,
    ) {
        let mut broken = BTreeSet::new();
        for (outcome, trace) in outcomes {
            self.sources.extend(trace);
            self.add(root, outcome, &mut broken);
        }
        self.skipped
            .extend(crate::skipped::reported(root).into_iter().filter(|file| {
                file.reason != crate::skipped::EXCLUDED_FILE
                    || !crate::left_out::was_read(&root.join(&file.path))
            }));
        self.failed.extend(
            crate::skipped::take_unread()
                .into_iter()
                .filter(|(path, _)| {
                    crate::skipped::is_needed(path)
                        || !broken.contains(path) && !resolver.is_listed(path, path.is_dir())
                })
                .map(|(path, reason)| Failed {
                    path: engine::relative(root, &path),
                    message: format!(
                        "cannot read it: {reason}; {}",
                        crate::skipped::advice(&path, &reason)
                    ),
                    missing: None,
                    unread: true,
                }),
        );
        self.skipped.sort();
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Unknown {
    #[default]
    Fails,
    Ignored,
}

#[derive(Default)]
pub(crate) struct Mode {
    pub(crate) saves: Option<crate::write::Writers>,
    pub(crate) diff: bool,
    pub(crate) range: Option<Span>,
    pub(crate) trace: bool,
    pub(crate) unknown: Unknown,
    pub(crate) python_blocks: crate::python::Blocks,
}

enum FileOutcome {
    Clean,
    Kept,
    Ignored,
    Changed(Changed),
    Failed(Failed),
    Config(ConfigError),
    Skipped(Skipped),
    Partly(Box<Self>, Skipped),
    Unfinished(Box<Self>, Failed),
}

impl FileOutcome {
    fn partly(self, rel: &str, reason: &str) -> Self {
        match self {
            Self::Clean | Self::Changed(_) => {
                Self::Partly(Box::new(self), Skipped::new(rel, reason))
            }
            outcome => outcome,
        }
    }

    fn external_error(rel: &str, tool: crate::tools::Formatter, error: &anyhow::Error) -> Self {
        if let Some(config) = error.downcast_ref::<ConfigError>() {
            return Self::Config(config.clone());
        }
        if let Some(LeftAlone(reason)) = error.downcast_ref::<LeftAlone>() {
            return Self::Skipped(Skipped::new(rel, reason));
        }
        let explained = crate::tools::missing::with_formatter_way_out(error, tool);
        Self::Failed(Failed::external(rel, explained.as_ref().unwrap_or(error)))
    }

    fn unread(path: &Path, rel: &str) -> Self {
        match rasp_write::read(path) {
            Ok(bytes) if engine::is_video(&bytes) => Self::Skipped(Skipped {
                said: true,
                ..Skipped::by_design(rel, "binary")
            }),
            Ok(bytes) => Self::Skipped(Skipped::new(
                rel,
                not_text(rel, &bytes)
                    .or_else(|| engine::is_binary(&bytes).then_some("contains a NUL byte"))
                    .unwrap_or("changed while rasp was running"),
            )),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::Skipped(
                Skipped::by_design(rel, "was removed while rasp was running"),
            ),
            Err(error) => {
                crate::skipped::unread(path, &error);
                Self::Ignored
            }
        }
    }
}

pub(crate) fn not_text(rel: &str, bytes: &[u8]) -> Option<&'static str> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return NOT_TEXT.first().copied();
    };
    let kind = Kind::of_text(rel, text)?;
    if kind == RUST {
        return None;
    }
    if engine::is_binary(bytes) {
        return Some("contains a NUL byte");
    }
    matches!(kind, Kind::External(tool) if crate::tools::is_encoded(tool, text))
        .then_some("names another encoding than UTF-8")
}

pub(crate) fn unified_diff(rel: &str, before: &str, after: &str) -> String {
    similar::TextDiff::from_lines(before, after)
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{rel}"), &format!("b/{rel}"))
        .to_string()
}

pub(crate) fn formats_blocks(resolver: &Resolver, path: &Path) -> bool {
    resolver
        .resolve(path, Group::Markdown)
        .map_or(true, |settings| settings.options.embedded_formatting())
}

pub(crate) fn length_of(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX)
}

pub(crate) fn format_file(
    root: &Path,
    resolver: &Resolver,
    path: &Path,
    rel: &str,
    text: &str,
    range: Option<Span>,
) -> Result<Option<String>> {
    let Some(kind) = Kind::of_text(rel, text) else {
        bail!("no formatter handles {rel}");
    };
    let size = || length_of(text.as_bytes());
    if matches!(kind, Kind::External(tool) if off_by(resolver, path, tool, size).is_some()) {
        return Ok(None);
    }
    if let Kind::External(formatter) = kind {
        if kind == RUST {
            if let Some(reason) = crate::tools::rustfmt::unknown_modules(Path::new(".")) {
                bail!("{reason}");
            }
            if crate::tools::rustfmt::leaves_out(path)? {
                return Ok(None);
            }
        }
        let _working = rasp_crash::reading(kind.engine(), path);
        let home = resolver.home(path)?;
        return on_large_stack(|| {
            let settled = settle_external(root, formatter, path, rel, text, &home)?;
            let printer = external_printer(formatter, path, &home.config.fmt);
            settled_text(resolver, rel, text, settled, |formatted| {
                chosen_lines(path, text, formatted, range, &printer)
            })
        })?
        .map(Some);
    }
    let settings = resolver.resolve_sized(path, kind.group(), size)?;
    if settings.skip || Keep::skips_layout(rel, text, resolver.included(path)?).is_some() {
        return Ok(None);
    }
    let kind = match kind.with_parser(settings.options.parser) {
        Ok(kind) => kind,
        Err(parser) => {
            resolver.leave(rel, &unsupported(parser));
            return Ok(None);
        }
    };
    on_large_stack(|| {
        let _working = rasp_crash::reading(kind.engine(), path);
        let kept = Cell::default();
        let printer = Printer {
            yaml: yaml_in(kind),
            format: |text: &str| {
                format_with_blocks(path, kind, text, &settings.options, &resolver.blocks, &kept)
            },
        };
        let settled = stable::settle(text, &printer.format)
            .map(|settled| left_for_template(kind, text, &settings.options, settled, kept.get()))?;
        if let Kept::Part(reason) = kept.get() {
            resolver.keep(reason);
            resolver.warn(partly_formatted(rel, reason));
        } else if matches!(settled, Settled::Clean)
            && let Some(reason) = kept.get().whole_file()
        {
            resolver.skip(rel, reason);
        }
        settled_text(resolver, rel, text, settled, |formatted| {
            chosen_lines(path, text, formatted, range, &printer)
        })
    })?
    .map(Some)
}

fn chosen_lines(
    path: &Path,
    text: &str,
    formatted: &str,
    range: Option<Span>,
    printer: &Printer<impl Fn(&str) -> Result<String>>,
) -> Result<String> {
    let Some(span) = range else {
        return Ok(formatted.to_owned());
    };
    let part = formatted_part(text, formatted, span, printer)?;
    if crate::tools::keeps_code(path, text, formatted, &part)? {
        Ok(part)
    } else {
        Err(Left("needs more than the chosen lines to be formatted".to_owned()).into())
    }
}

fn settled_text(
    resolver: &Resolver,
    rel: &str,
    text: &str,
    settled: Settled,
    chosen: impl FnOnce(&str) -> Result<String>,
) -> Result<String> {
    let reason = match settled {
        Settled::Clean => return Ok(text.to_owned()),
        Settled::Becomes {
            text: formatted, ..
        } => match chosen(&formatted) {
            Ok(part) => return Ok(part),
            Err(error) => error.downcast::<Left>()?.0,
        },
        Settled::Never => stable::never(),
        Settled::LeftAlone(reason) => {
            resolver.skip(rel, &reason);
            return Ok(text.to_owned());
        }
        Settled::Left(reason) => reason,
    };
    resolver.leave(rel, &reason);
    Ok(text.to_owned())
}

fn settle_external(
    root: &Path,
    tool: crate::tools::Formatter,
    path: &Path,
    rel: &str,
    text: &str,
    home: &Arc<crate::config::Home>,
) -> Result<Settled> {
    if tool.is_sqruff() {
        return crate::tools::settle(path, text);
    }
    if tool == crate::tools::Formatter::ClangFormat {
        return crate::tools::settle_cfamily(path, text);
    }
    let format = |text: &str| crate::tools::format(tool, path, text, &home.config.fmt);
    if tool.settles() {
        return stable::settle_once(text, format);
    }
    let since = crate::cache::Later::from_now();
    let first = match stable::first(text, format)? {
        Ok(first) => first,
        Err(settled) => return Ok(settled),
    };
    if tool.is_built_in() {
        return stable::resume(text, first, format);
    }
    let caches =
        external_cache::Caches::open(root, vec![(tool, path.to_path_buf(), Arc::clone(home))]);
    let pending = match caches.lookup_text(tool, path, rel, text) {
        external_cache::Cached::Known(settled) => return Ok(settled),
        external_cache::Cached::Miss(pending) => {
            pending.filter(|_| caches.were_quiet(tool, path, since))
        }
    };
    let settled = stable::resume(text, first, format)?;
    caches.store(tool, path, pending, text, &settled);
    caches.keep();
    Ok(settled)
}

const NOT_TEXT: [&str; 3] = [
    "could not be read as UTF-8 text",
    "contains a NUL byte",
    "names another encoding than UTF-8",
];

fn is_unread(reason: &str) -> bool {
    NOT_TEXT.contains(&reason) || crate::skipped::is_over_the_limit(reason)
}

fn is_video(rel: &str, bytes: &[u8]) -> bool {
    let synced = |starts: [usize; 3]| starts.iter().all(|&at| bytes.get(at) == Some(&0x47));
    matches!(extension(rel).as_str(), "ts" | "mts")
        && (synced([0, 188, 376]) || synced([4, 196, 388]))
}

fn head(path: &Path) -> Vec<u8> {
    let mut head = Vec::new();
    let _read = rasp_write::once_let_go(path, || {
        head.clear();
        std::fs::File::open(path)?.take(4096).read_to_end(&mut head)
    });
    head
}

const fn probes(tool: crate::tools::Formatter) -> Option<[&'static str; 2]> {
    use crate::tools::Formatter;
    const BROKEN: &str = ")))    (((\n";
    let untidy = match tool {
        Formatter::Shfmt => "echo    probe\n",
        Formatter::Gofmt => "package    probe\n",
        Formatter::SwiftFormat | Formatter::Ktlint => "val    probe    =    1\n",
        Formatter::Dart | Formatter::Java => "class    Probe    {}\n",
        Formatter::Terraform => "probe    =    1\n",
        Formatter::ClangFormat => "int    probe    ;\n",
        Formatter::Buf => "syntax    =    \"proto3\"    ;\n",
        #[cfg(feature = "php")]
        Formatter::Mago => {
            return Some(["<?php\n$probe    =    1    ;\n", "<?php\n)))    (((\n"]);
        }
        Formatter::Rubocop | Formatter::Rustfmt => return None,
        #[cfg(feature = "sql")]
        Formatter::Sqruff => return None,
    };
    Some([untidy, BROKEN])
}

pub(crate) fn skips_the_name(rel: &str) -> bool {
    name_skip(rel).is_some() && Kind::detect(rel) != Some(RUST)
}

fn name_skip(rel: &str) -> Option<&'static str> {
    engine::name_skip(rel).or_else(|| crate::keep::is_a_lockfile(rel).then_some("lock file"))
}

pub(crate) fn left_out(
    root: &Path,
    rel: &str,
    resolver: &Resolver,
    size: impl Fn() -> u64,
) -> Result<bool> {
    let path = root.join(rel);
    let Some(kind) = Kind::of_file(&path, rel) else {
        return Ok(true);
    };
    if matches!(kind, Kind::External(tool) if off_by(resolver, &path, tool, &size).is_some()) {
        return Ok(true);
    }
    if kind == RUST {
        return crate::tools::rustfmt::is_left_out(&path);
    }
    let head = head(&path);
    if engine::skip_by_name(rel)
        || is_video(rel, &head)
        || is_xml(&path, &String::from_utf8_lossy(&head))
        || !kind.native()
    {
        return Ok(true);
    }
    let Kind::External(tool) = kind else {
        let head = String::from_utf8_lossy(&head);
        let is_minified = |included| Keep::skips_layout(rel, &head, included).is_some();
        return Ok(resolver.included(&path).is_ok_and(is_minified)
            || resolver
                .resolve_sized(&path, kind.group(), size)
                .is_ok_and(|settings| settings.skip));
    };
    if tool == crate::tools::Formatter::Rubocop {
        return Ok(crate::tools::ruby_leaves_out(&path));
    }
    let Ok(home) = resolver.home(&path) else {
        return Ok(false);
    };
    Ok(probes(tool).is_some_and(|probes| {
        probes.into_iter().all(|probe| {
            crate::tools::format(tool, &path, probe, &home.config.fmt)
                .is_ok_and(|formatted| formatted == probe)
        })
    }))
}

pub(crate) fn may_format(root: &Path, path: &Path) -> bool {
    let rel = engine::relative(root, path);
    Kind::of_file(path, &rel).is_some() || engine::name_skip(&rel).is_some()
}

pub(crate) fn has_formatter(path: &Path, rel: &str) -> bool {
    Kind::of_file(path, rel).is_some_and(Kind::native)
}

impl Report {
    fn excuse(&mut self, root: &Path, resolver: &Resolver) -> Result<()> {
        on_large_stacks(|| {
            self.skipped
                .par_iter_mut()
                .filter(|file| !file.by_design && is_unread(&file.reason))
                .try_for_each(|file| {
                    let size = || size_of(&root.join(&file.path));
                    if left_out(root, &file.path, resolver, size)? {
                        (file.by_design, file.said) = (true, true);
                    }
                    Ok(())
                })
        })?
    }

    fn close<'a>(
        &mut self,
        root: &Path,
        saves: Option<crate::write::Writers>,
        checked: impl IntoIterator<Item = &'a Path>,
    ) {
        let unsaved = saves.map_or_else(Vec::new, |saves| saves.finish_among(checked));
        let failed: Vec<Failed> = unsaved
            .iter()
            .map(|unsaved| Failed::unsaved(&engine::relative(root, &unsaved.path), &unsaved.error))
            .collect();
        let paths: BTreeSet<&str> = failed.iter().map(|failed| &*failed.path).collect();
        self.changed
            .retain(|changed| !paths.contains(&*changed.path));
        self.failed.extend(failed);
        let folder = format!("{}{}", root.display(), std::path::MAIN_SEPARATOR);
        for failed in &mut self.failed {
            if failed.message.contains(&folder) {
                failed.message = failed.message.replace(&folder, "");
            }
        }
        self.changed.sort_by(|a, b| a.path.cmp(&b.path));
        self.failed.sort_by(|a, b| a.path.cmp(&b.path));
        self.sources.sort();
    }
}

fn note_replaced(files: &[(PathBuf, String, Kind)]) {
    let formatters = files
        .iter()
        .filter_map(|(_, _, kind)| match kind {
            Kind::External(tool) => Some(*tool),
            _ => None,
        })
        .collect();
    crate::tools::note_replaced(&formatters);
}

fn is_rust(path: &Path) -> bool {
    crate::tools::rust::is_rust(&path.to_string_lossy())
}

fn note_skipped_links(request: &Request<'_>, files: &[(PathBuf, String, Kind)]) -> Result<()> {
    if request.only.is_some() {
        return Ok(());
    }
    let checked = files.iter().map(|(path, _, _)| path.as_path()).collect();
    crate::tools::ruby::note_skipped_links(request.root, &request.paths, &checked, request.tree)
}

fn to_format(
    request: &Request<'_>,
    groups: Vec<crate::config::Group>,
    resolver: &Resolver,
    named: &FxHashSet<&PathBuf>,
    skipped: &mut Vec<Skipped>,
) -> Result<Vec<PathBuf>> {
    let targets = if request.paths.is_empty() {
        vec![request.root.to_path_buf()]
    } else {
        request.paths.clone()
    };
    let starts = LazyCell::new(|| {
        let starts = targets.iter().map(PathBuf::as_path);
        starts.collect::<FxHashSet<_>>()
    });
    let mut last_folder = crate::left_out::LastFolder::default();
    let selected = engine::flattened(groups);
    let size = |path: &PathBuf| {
        (!resolver.ignored(path)).then(|| {
            let is_python = crate::python::is_python(path);
            if is_python || is_rust(path) {
                return (is_python, 0);
            }
            let len = std::fs::metadata(path).map_or(0, |meta| meta.len());
            (is_python, len)
        })
    };
    let sizes: Vec<Option<(bool, u64)>> =
        on_large_stacks(|| selected.par_iter().map(size).collect())?;
    let selected: Vec<PathBuf> = selected
        .into_iter()
        .zip(sizes)
        .filter(|(path, size)| {
            if size.is_none() && named.contains(path) && !crate::python::is_python(path) {
                skipped.push(Skipped::new(
                    &engine::relative(request.root, path),
                    crate::skipped::IGNORED,
                ));
            }
            let is_kept = size.is_some_and(|(_, size)| {
                size <= crate::skipped::MAX_BYTES
                    || may_be_formatted(path, named.contains(path))
                        && !crate::skipped::too_large(path, size)
            });
            if is_kept
                && size.is_some_and(|(is_python, _)| is_python)
                && last_folder.is_below_a_left_out_name(path)
            {
                crate::left_out::python_file(|path| starts.contains(path), path);
            }
            is_kept
        })
        .map(|(path, _)| path)
        .collect();
    let (selected, opted_out) = crate::tools::rustfmt::in_scope(selected)?;
    skipped.extend(
        opted_out
            .iter()
            .filter(|path| named.contains(path))
            .map(|path| {
                Skipped::by_design(
                    &engine::relative(request.root, path),
                    "is left out by `#[rustfmt::skip]`",
                )
            }),
    );
    Ok(selected)
}

fn may_be_formatted(path: &Path, is_named: bool) -> bool {
    is_named || path.extension().is_none() || Kind::detect(&path.to_string_lossy()).is_some()
}

fn sorted_out(
    request: &Request<'_>,
    resolver: &Resolver,
    selected: Vec<PathBuf>,
    unknown: Unknown,
    skipped: &mut Vec<Skipped>,
) -> Result<(Files, Vec<Failed>)> {
    let named: FxHashSet<&PathBuf> = request.paths.iter().collect();
    let scoped = crate::tools::in_scope(request.root, selected, true, None)?;
    let mut files = Vec::with_capacity(scoped.len());
    let mut unhandled = Vec::new();
    for path in scoped {
        let rel = engine::relative(request.root, &path);
        match Kind::of_file(&path, &rel) {
            Some(kind) if !skips_the_name(&rel) => {
                let off = match kind {
                    Kind::External(tool) => off_by(resolver, &path, tool, || size_of(&path)),
                    _ => None,
                };
                if let Some(reason) = off {
                    skipped.push(by_config(&rel, reason));
                } else if kind.native() {
                    files.push((path, rel, kind));
                }
            }
            _ => {
                let Some(found) = unformattable(named.contains(&path), &path, &rel) else {
                    continue;
                };
                match found.settle(rel, unknown) {
                    Ok(file) => skipped.extend(file),
                    Err(failed) => unhandled.push(failed),
                }
            }
        }
    }
    note_skipped_links(request, &files)?;
    Ok((files, unhandled))
}

fn without_its_modules(root: &Path, rel: &str, kind: Kind) -> Option<Failed> {
    if kind != RUST {
        return None;
    }
    Some(Failed {
        path: rel.to_owned(),
        message: crate::tools::rustfmt::unknown_modules(root)?,
        missing: None,
        unread: false,
    })
}

fn joined<T>(thread: std::thread::ScopedJoinHandle<'_, T>) -> T {
    thread
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

pub(crate) fn run(
    request: &Request<'_>,
    groups: Vec<crate::config::Group>,
    resolver: &Resolver,
    mode: Mode,
    progress: &(dyn Fn(usize) + Sync),
) -> Result<Report> {
    let started = Instant::now();
    let view = &mode;
    let named: FxHashSet<&PathBuf> = request.paths.iter().collect();
    let mut skipped = Vec::new();
    if let [only] = groups.as_slice() {
        resolver.share(Arc::clone(&only.home));
    }
    let selected = to_format(request, groups, resolver, &named, &mut skipped)?;
    let (files, unhandled) = sorted_out(request, resolver, selected, mode.unknown, &mut skipped)?;
    let total = files.len();
    note_replaced(&files);
    let caches = on_large_stacks(|| external_caches(request.root, &files, resolver, view))?;
    let (files, batched) = split_batched(files);
    let done = AtomicUsize::new(total - files.len());
    let (php, files) = split_php(files);
    let (sql, files) = split_sql(files);
    let results = result_cache(request.root, view);
    let format_one = |(path, rel, kind): &(PathBuf, String, Kind)| {
        count_file(&done, progress);
        if let Some(failed) = without_its_modules(request.root, rel, *kind) {
            return Some((FileOutcome::Failed(failed), None));
        }
        let Some(_working) = rasp_crash::working(kind.engine(), path) else {
            return Some((given_up(kind.engine(), path, rel, view), None));
        };
        if let Kind::External(formatter) = kind {
            return external_with(&caches, *formatter, path, rel, resolver, view)
                .map(|outcome| (outcome, None));
        }
        if let Some(results) = &results {
            return cached(results, resolver, view, path, rel, *kind);
        }
        uncached(resolver, view, path, rel, *kind)
    };
    let pass = |last: bool| {
        files
            .par_iter()
            .enumerate()
            .filter(move |(_, file)| settings_last::is_last(view, file) == last)
            .filter_map(|(index, file)| Some((index, format_one(file)?)))
    };
    let php_pass = || {
        php_batches(&php)
            .into_par_iter()
            .with_max_len(1)
            .flat_map_iter(|batch| {
                progress(done.fetch_add(batch.len(), Ordering::Relaxed) + batch.len());
                format_php(batch, view, &caches, resolver)
            })
            .map(|outcome| (usize::MAX, outcome))
    };
    let has_workers = batched.is_empty() || rasp_write::other_threads_have_workers();
    settings_last::read_before_writing(resolver, view, &files)?;
    let (outcomes, batched_outcomes) = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(batched.len());
        let mut without_threads = Outcomes::new();
        for (tool, batch) in &batched {
            let work = || format_batch(*tool, batch, view, &caches, resolver);
            let thread = || std::thread::Builder::new().spawn_scoped(scope, work).ok();
            match has_workers.then(thread).flatten() {
                Some(handle) => handles.push(handle),
                None => without_threads.extend(on_large_stacks(work)?),
            }
        }
        let format_the_sql = || {
            format_sql(&sql, view, &caches, resolver, &|| {
                count_file(&done, progress);
            })
        };
        let thread = std::thread::Builder::new();
        let sql_thread = (!sql.is_empty())
            .then(|| thread.spawn_scoped(scope, format_the_sql).ok())
            .flatten();
        let without_a_thread = sql_thread.is_none().then(format_the_sql);
        let outcomes = on_large_stacks(|| pass(false).chain(php_pass()).collect::<Vec<_>>());
        let batched: Outcomes = handles
            .into_iter()
            .chain(sql_thread)
            .flat_map(joined)
            .chain(without_threads)
            .chain(without_a_thread.into_iter().flatten())
            .collect();
        anyhow::Ok((outcomes, batched))
    })?;
    on_large_stacks(|| caches.keep())?;
    let mut outcomes = outcomes?;
    if files.iter().any(|file| settings_last::is_last(view, file)) {
        outcomes.extend(on_large_stacks(|| pass(true).collect::<Vec<_>>())?);
        outcomes.sort_by_key(|(index, _)| *index);
    }
    progress(total);
    let mut report = Report {
        notes: resolver.notes(),
        ..Report::default()
    };
    report.notes.extend(crate::tools::take_notes());
    report.skipped = skipped;
    report.failed = unhandled;
    report.gather(
        request.root,
        resolver,
        outcomes
            .into_iter()
            .map(|(_, outcome)| outcome)
            .chain(batched_outcomes),
    );
    report.excuse(request.root, resolver)?;
    let named: LazyCell<HashSet<String>, _> = LazyCell::new(|| {
        let relative = |path: &&PathBuf| engine::relative(request.root, path);
        named.iter().map(relative).collect()
    });
    for file in &mut report.skipped {
        file.said |= crate::skipped::is_left_out_by_project(file) && !named.contains(&file.path);
    }
    let batched = batched.iter().flat_map(|(_, batch)| batch);
    let checked = looked_at(resolver, files.iter().chain(&php).chain(batched), &sql);
    report.close(request.root, mode.saves, checked);
    report.duration = started.elapsed();
    Ok(report)
}

fn looked_at<'a>(
    resolver: &Resolver,
    files: impl Iterator<Item = &'a (PathBuf, String, Kind)>,
    sql: &'a [SqlFile],
) -> impl Iterator<Item = &'a Path> {
    files
        .filter(|(path, _, kind)| !is_left_out(resolver, path, *kind))
        .map(|(path, ..)| path.as_path())
        .chain(sql.iter().map(|(path, ..)| path.as_path()))
}

fn is_left_out(resolver: &Resolver, path: &Path, kind: Kind) -> bool {
    !matches!(kind, Kind::External(_))
        && resolver
            .resolve_file(path, kind.group())
            .is_ok_and(|settings| settings.skip)
}

pub(crate) fn left_unformatted(path: &str, reason: &str) -> String {
    let note = if keeps_a_part(reason) {
        partly_formatted(path, reason)
    } else {
        format!("{path} {reason}, so it was left unformatted")
    };
    crate::style::visible_lines(&note).into_owned()
}

const RUST: Kind = Kind::External(crate::tools::Formatter::Rustfmt);

fn off_by(
    resolver: &Resolver,
    path: &Path,
    formatter: crate::tools::Formatter,
    size: impl FnOnce() -> u64,
) -> Option<String> {
    if resolver.excluded(path) {
        return Some(crate::skipped::EXCLUDED_BY_FMT.to_owned());
    }
    let home = resolver.home(path).ok()?;
    if home.config.fmt.off.contains(&formatter) {
        return Some(crate::skipped::OFF_BY_FMT.to_owned());
    }
    resolver.external_left_out(path, size)
}

pub(crate) fn left_out_by_a_table(
    resolver: &Resolver,
    path: &Path,
    rel: &str,
    text: &[u8],
) -> Option<String> {
    let size = || length_of(text);
    match Kind::of_text(rel, &String::from_utf8_lossy(text))? {
        Kind::External(tool) => off_by(resolver, path, tool, size),
        kind => {
            let settings = resolver.resolve_sized(path, kind.group(), size);
            settings.ok()?.by_table
        }
    }
}

fn by_config(rel: &str, reason: impl Into<String>) -> Skipped {
    Skipped {
        said: true,
        ..Skipped::by_design(rel, reason)
    }
}

enum Unformattable {
    Skipped(Skipped),
    Unknown,
}

impl Unformattable {
    fn settle(self, rel: String, unknown: Unknown) -> Result<Option<Skipped>, Failed> {
        match self {
            Self::Skipped(file) => return Ok(Some(file)),
            Self::Unknown if unknown == Unknown::Ignored => {
                return Ok(Some(Skipped::by_design(&rel, "has no formatter in rasp")));
            }
            Self::Unknown => {}
        }
        Err(Failed {
            path: rel,
            message: "rasp has no formatter for it; leave it out or pass --ignore-unknown"
                .to_owned(),
            missing: None,
            unread: false,
        })
    }
}

fn unformattable(asked: bool, path: &Path, rel: &str) -> Option<Unformattable> {
    if let Some(reason) = name_skip(rel)
        && (!asked || reason == "lock file" || Kind::detect(rel).is_some())
    {
        let known = asked || reason == "lock file" || Kind::detect(rel).is_some_and(Kind::native);
        return known.then(|| {
            Unformattable::Skipped(Skipped {
                said: !asked,
                ..Skipped::by_design(rel, format!("is left out by its name ({reason})"))
            })
        });
    }
    if !asked {
        return None;
    }
    if crate::python::is_python(path) || crate::python::is_named(path, crate::python::Mode::Format)
    {
        return None;
    }
    match crate::cli::python_script(path) {
        Ok(true) => None,
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            crate::skipped::unread(path, &error);
            None
        }
        _ => Some(Unformattable::Unknown),
    }
}

fn turned_off(rel: &str, settings: &discover::Resolved) -> FileOutcome {
    if let Some(reason) = &settings.by_table {
        return FileOutcome::Skipped(by_config(rel, reason));
    }
    let by = settings
        .source
        .as_deref()
        .and_then(Path::file_name)
        .map_or_else(|| "its config".into(), std::ffi::OsStr::to_string_lossy);
    FileOutcome::Skipped(by_config(rel, format!("is left out by {by}")))
}

fn unsupported(parser: Parser) -> String {
    format!(
        "is set to prettier's `{}` parser, which rasp does not support",
        parser.name()
    )
}

fn given_up(engine: &str, path: &Path, rel: &str, mode: &Mode) -> FileOutcome {
    let before = clean(path, rel, mode);
    if matches!(before, FileOutcome::Changed(_)) {
        return before;
    }
    rasp_crash::tell(engine, path);
    FileOutcome::Failed(Failed {
        path: rel.to_owned(),
        message: rasp_crash::left_out(engine, path).unwrap_or_default(),
        unread: false,
        missing: None,
    })
}

fn uncached(
    resolver: &Resolver,
    mode: &Mode,
    path: &Path,
    rel: &str,
    kind: Kind,
) -> Option<(FileOutcome, Option<(String, String)>)> {
    let Some(text) = engine::read_source(path, rel) else {
        return (!engine::skip_by_name(rel)).then(|| (FileOutcome::unread(path, rel), None));
    };
    let settings = match resolver.resolve_file(path, kind.group()) {
        Ok(settings) => settings,
        Err(error) => {
            let outcome = match error.downcast::<ConfigError>() {
                Ok(config) => FileOutcome::Config(config),
                Err(error) => FileOutcome::Failed(Failed {
                    path: rel.to_owned(),
                    message: format!("{error:#}"),
                    missing: None,
                    unread: false,
                }),
            };
            return Some((outcome, None));
        }
    };
    let trace = mode.trace.then(|| {
        let source = settings
            .source
            .as_ref()
            .map_or_else(|| "defaults".to_owned(), |p| p.display().to_string());
        let source = format!("{source} ({:?})", settings.origin);
        (rel.to_owned(), source)
    });
    if settings.skip {
        return Some((turned_off(rel, &settings), trace));
    }
    let kind = match kind.with_parser(settings.options.parser) {
        Ok(kind) => kind,
        Err(parser) => return Some((kept(rel, &unsupported(parser), mode), trace)),
    };
    let outcome = native(
        (path, resolver.included(path).unwrap_or_default()),
        rel,
        kind,
        &text,
        &settings.options,
        mode,
    );
    Some((outcome, trace))
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum Verdict {
    Clean,
    Changes { added: usize, removed: usize },
}

impl Verdict {
    const fn of(outcome: &FileOutcome) -> Option<Self> {
        match outcome {
            FileOutcome::Clean => Some(Self::Clean),
            FileOutcome::Changed(changed) if changed.kept.is_none() => Some(Self::Changes {
                added: changed.added,
                removed: changed.removed,
            }),
            _ => None,
        }
    }

    const fn is_enough(self, mode: &Mode) -> bool {
        matches!(self, Self::Clean) || !(mode.saves.is_some() || mode.diff)
    }

    fn outcome(self, rel: &str) -> FileOutcome {
        match self {
            Self::Clean => FileOutcome::Clean,
            Self::Changes { added, removed } => FileOutcome::Changed(Changed {
                path: rel.to_owned(),
                added,
                removed,
                diff: None,
                kept: None,
            }),
        }
    }
}

fn cached(
    results: &crate::cache::ResultCache,
    resolver: &Resolver,
    mode: &Mode,
    path: &Path,
    rel: &str,
    kind: Kind,
) -> Option<(FileOutcome, Option<(String, String)>)> {
    if engine::skip_by_name(rel) {
        return None;
    }
    let not_text = || Some((FileOutcome::unread(path, rel), None));
    let settings = match resolver.resolve_file(path, kind.group()) {
        Ok(settings) => settings,
        Err(error) => {
            if engine::read_source(path, rel).is_none() {
                return not_text();
            }
            let outcome = match error.downcast::<ConfigError>() {
                Ok(config) => FileOutcome::Config(config),
                Err(error) => FileOutcome::Failed(Failed {
                    path: rel.to_owned(),
                    message: format!("{error:#}"),
                    missing: None,
                    unread: false,
                }),
            };
            return Some((outcome, None));
        }
    };
    if settings.skip && engine::read_source(path, rel).is_none() {
        return not_text();
    }
    let trace = mode.trace.then(|| {
        let source = settings
            .source
            .as_ref()
            .map_or_else(|| "defaults".to_owned(), |p| p.display().to_string());
        (rel.to_owned(), format!("{source} ({:?})", settings.origin))
    });
    if settings.skip {
        return Some((turned_off(rel, &settings), trace));
    }
    let kind = match kind.with_parser(settings.options.parser) {
        Ok(kind) => kind,
        Err(parser) => return Some((kept(rel, &unsupported(parser), mode), trace)),
    };
    let blocks = if matches!(kind.group(), Group::Markdown) {
        mode.python_blocks.key(path)
    } else {
        String::new()
    };
    let key = format!(
        "{rel}\n{:032x}",
        twox_hash::XxHash3_128::oneshot(
            format!("{kind:?}{}{blocks}", described(&settings.options)).as_bytes()
        )
    );
    let is_enough = |verdict: &Verdict| {
        let is_sure = matches!(verdict, Verdict::Clean) || !crate::skipped::may_be_listed(path);
        is_sure && verdict.is_enough(mode)
    };
    let mut pending = match results.lookup(path, (&key, 0), is_enough) {
        Lookup::Hit(Verdict::Clean) => return Some((clean(path, rel, mode), trace)),
        Lookup::Hit(verdict) => return Some((verdict.outcome(rel), trace)),
        Lookup::Miss(pending) => pending,
    };
    let bytes = pending
        .as_mut()
        .map(Pending::take_bytes)
        .or_else(|| engine::read_bytes(path));
    let Some(text) = bytes.and_then(engine::decode) else {
        return Some((FileOutcome::unread(path, rel), trace));
    };
    let outcome = native(
        (path, resolver.included(path).unwrap_or_default()),
        rel,
        kind,
        &text,
        &settings.options,
        mode,
    );
    let verdict = Verdict::of(&outcome).filter(|verdict| verdict.is_enough(mode));
    if let (Some(pending), Some(verdict)) = (pending, verdict) {
        results.store(pending, &verdict);
    }
    Some((outcome, trace))
}

fn described(options: &Options) -> Arc<str> {
    thread_local! {
        static KNOWN: RefCell<FxHashMap<Options, Arc<str>>> = RefCell::default();
    }
    KNOWN.with_borrow_mut(|known| {
        let entry = known.entry(*options);
        Arc::clone(entry.or_insert_with(|| format!("{options:?}").into()))
    })
}

fn native(
    (path, included): (&Path, Included),
    rel: &str,
    kind: Kind,
    text: &str,
    options: &Options,
    mode: &Mode,
) -> FileOutcome {
    if let Some(keep) = Keep::skips_layout(rel, text, included) {
        return FileOutcome::Skipped(Skipped::by_design(rel, format!("is {}", keep.one())));
    }
    let kept = Cell::default();
    let printer = Printer {
        yaml: yaml_in(kind),
        format: |text: &str| {
            format_with_blocks(path, kind, text, options, &mode.python_blocks, &kept)
        },
    };
    let settled = stable::settle(text, &printer.format)
        .map(|settled| left_for_template(kind, text, options, settled, kept.get()));
    let outcome = match settled {
        Ok(Settled::Clean) => match (kept.get(), kept.get().whole_file()) {
            (_, Some(reason)) => FileOutcome::Skipped(Skipped::new(rel, reason)),
            (Kept::Part(reason), None) => clean(path, rel, mode).partly(rel, reason),
            _ => clean(path, rel, mode),
        },
        Ok(settled) => {
            let outcome = finish(path, rel, text, &settled, mode, &printer);
            if let Kept::Part(reason) = kept.get() {
                outcome.partly(rel, reason)
            } else {
                outcome
            }
        }
        Err(error) => FileOutcome::Failed(Failed {
            path: rel.to_owned(),
            message: format!("{error:#}"),
            missing: None,
            unread: false,
        }),
    };
    let left = if options.embedded_formatting() {
        mode.python_blocks.left_in(path, text)
    } else {
        None
    };
    match left {
        Some(message)
            if matches!(
                outcome,
                FileOutcome::Clean | FileOutcome::Changed(_) | FileOutcome::Partly(..)
            ) =>
        {
            let failed = Failed {
                path: rel.to_owned(),
                message,
                missing: None,
                unread: false,
            };
            FileOutcome::Unfinished(Box::new(outcome), failed)
        }
        _ => outcome,
    }
}

fn left_for_template(
    kind: Kind,
    text: &str,
    options: &Options,
    settled: Settled,
    kept: Kept,
) -> Settled {
    if kept == Kept::Page && matches!(settled, Settled::Becomes { .. }) {
        return Settled::Left(TEMPLATE.to_owned());
    }
    if matches!(settled, Settled::Clean) && leaves_template(kind, text, options) {
        return Settled::Left("is completed by ERB".to_owned());
    }
    settled
}

#[cfg(feature = "js")]
fn leaves_template(kind: Kind, text: &str, options: &Options) -> bool {
    let yaml = oxc::Language::Yaml;
    matches!(kind, Kind::Oxc(oxc::Language::Yaml))
        && (options.require_pragma != Some(true) || has_pragma(kind, text))
        && erb::leaves_as_written(text, |text| oxc::format(options, yaml, text))
}

#[cfg(not(feature = "js"))]
const fn leaves_template(_: Kind, _: &str, _: &Options) -> bool {
    false
}

fn format_with_blocks(
    path: &Path,
    kind: Kind,
    text: &str,
    options: &Options,
    blocks: &crate::python::Blocks,
    kept: &Cell<Kept>,
) -> Result<String> {
    if !matches!(kind.group(), Group::Markdown) || !options.embedded_formatting() {
        return format_or_leave(path, kind, text, options, kept);
    }
    let formatted = format_or_leave(path, kind, text, options, kept)?;
    Ok(blocks
        .format(path, &formatted, verbatim_lines)?
        .unwrap_or(formatted))
}

#[cfg(not(feature = "js"))]
const fn verbatim_lines(_: &str, _: &dyn Fn(&str) -> bool) -> Vec<std::ops::Range<usize>> {
    Vec::new()
}

type Outcomes = Vec<(FileOutcome, Option<(String, String)>)>;

fn external_caches(
    root: &Path,
    files: &[(PathBuf, String, Kind)],
    resolver: &Resolver,
    mode: &Mode,
) -> external_cache::Caches {
    if mode.range.is_some() {
        return external_cache::Caches::none();
    }
    let external = files
        .iter()
        .filter_map(|(path, _, kind)| match kind {
            Kind::External(tool) => Some((*tool, path.clone(), resolver.home(path).ok()?)),
            _ => None,
        })
        .collect();
    external_cache::Caches::open(root, external)
}

fn external_with(
    caches: &external_cache::Caches,
    tool: crate::tools::Formatter,
    path: &Path,
    rel: &str,
    resolver: &Resolver,
    mode: &Mode,
) -> Option<FileOutcome> {
    match resolver.home(path) {
        Ok(home) => external(caches, tool, path, rel, &home.config.fmt, mode),
        Err(error) => Some(FileOutcome::Failed(Failed {
            path: rel.to_owned(),
            message: format!("{error:#}"),
            missing: None,
            unread: false,
        })),
    }
}

fn source(tool: crate::tools::Formatter, bytes: Option<Vec<u8>>) -> Option<String> {
    if tool == crate::tools::Formatter::Rustfmt {
        return String::from_utf8(bytes?).ok();
    }
    engine::decode(bytes?).filter(|text| !crate::tools::is_encoded(tool, text))
}

const fn yaml_in(kind: Kind) -> Yaml {
    match kind.group() {
        Group::Yaml => Yaml::All,
        Group::Markdown | Group::Css => Yaml::FrontMatter,
        _ => Yaml::None,
    }
}

fn external_printer<'a>(
    tool: crate::tools::Formatter,
    path: &'a Path,
    config: &'a crate::config::FmtConfig,
) -> Printer<impl Fn(&str) -> Result<String> + use<'a>> {
    Printer {
        yaml: Yaml::None,
        format: move |text: &str| crate::tools::format(tool, path, text, config),
    }
}

fn external(
    caches: &external_cache::Caches,
    tool: crate::tools::Formatter,
    path: &Path,
    rel: &str,
    config: &crate::config::FmtConfig,
    mode: &Mode,
) -> Option<FileOutcome> {
    let is_rust = tool == crate::tools::Formatter::Rustfmt;
    if is_rust
        && let Ok(meta) = std::fs::metadata(path)
        && meta.len() > crate::skipped::MAX_BYTES
    {
        return Some(if crate::tools::rustfmt::is_opted_out(path) {
            FileOutcome::Clean
        } else {
            _ = crate::skipped::too_large(path, meta.len());
            FileOutcome::Ignored
        });
    }
    let printer = external_printer(tool, path, config);
    if !is_rust && engine::skip_by_name(rel) {
        return None;
    }
    let (settled, pending, bytes) = match caches.lookup(tool, path, rel) {
        Found::Clean => return Some(clean(path, rel, mode)),
        Found::Known(settled, bytes) => (Some(settled), None, Some(bytes)),
        Found::New(pending, bytes) => (None, pending, bytes),
    };
    let Some(text) = source(tool, bytes) else {
        return Some(if is_rust && crate::tools::rustfmt::is_opted_out(path) {
            FileOutcome::Clean
        } else {
            FileOutcome::unread(path, rel)
        });
    };
    if let Some(settled) = settled {
        return Some(finish(path, rel, &text, &settled, mode, &printer));
    }
    let settled = if tool.is_sqruff() {
        crate::tools::settle(path, &text)
    } else if tool.settles() {
        stable::settle_once(&text, &printer.format).or_else(LeftAlone::settled)
    } else if tool == crate::tools::Formatter::ClangFormat {
        crate::tools::settle_cfamily(path, &text)
    } else {
        stable::settle(&text, &printer.format).or_else(LeftAlone::settled)
    };
    Some(match settled {
        Ok(settled) => {
            caches.store(tool, path, pending, &text, &settled);
            finish(path, rel, &text, &settled, mode, &printer)
        }
        Err(error) => FileOutcome::external_error(rel, tool, &error),
    })
}

fn result_cache(root: &Path, mode: &Mode) -> Option<crate::cache::ResultCache> {
    (mode.range.is_none())
        .then(|| crate::cache::ResultCache::open(root, "fmt", crate::cache::namespace("fmt", &[])))
        .filter(crate::cache::ResultCache::enabled)
}

type Files = Vec<(PathBuf, String, Kind)>;

const PHP_BATCH_BYTES: u64 = 1024 * 1024;

fn split_php(files: Files) -> (Files, Files) {
    #[cfg(feature = "php")]
    return files
        .into_iter()
        .partition(|(_, _, kind)| *kind == Kind::External(crate::tools::Formatter::Mago));
    #[cfg(not(feature = "php"))]
    (Vec::new(), files)
}

fn php_batches(files: &[(PathBuf, String, Kind)]) -> Vec<&[(PathBuf, String, Kind)]> {
    let most = files.len().div_ceil(thread_count() * 4).clamp(4, 64);
    let mut batches = Vec::new();
    let mut rest = files;
    while !rest.is_empty() {
        let mut bytes = 0;
        let fits = rest
            .iter()
            .take(most)
            .take_while(|(path, ..)| {
                bytes += std::fs::metadata(path).map_or(0, |meta| meta.len());
                bytes <= PHP_BATCH_BYTES
            })
            .count();
        let (batch, later) = rest.split_at(fits.max(1));
        batches.push(batch);
        rest = later;
    }
    batches
}

fn format_php(
    batch: &[(PathBuf, String, Kind)],
    mode: &Mode,
    caches: &external_cache::Caches,
    resolver: &Resolver,
) -> Outcomes {
    match batch.first() {
        Some((_, _, Kind::External(tool))) => format_batch(*tool, batch, mode, caches, resolver),
        _ => Vec::new(),
    }
}

type SqlFile = (PathBuf, String, crate::tools::Formatter);

fn split_sql(files: Files) -> (Vec<SqlFile>, Files) {
    let mut sql = Vec::new();
    let mut rest = Vec::with_capacity(files.len());
    for (path, rel, kind) in files {
        match kind {
            Kind::External(tool) if tool.is_sqruff() => sql.push((path, rel, tool)),
            _ => rest.push((path, rel, kind)),
        }
    }
    (sql, rest)
}

fn count_file(done: &AtomicUsize, progress: &(dyn Fn(usize) + Sync)) {
    let count = done.fetch_add(1, Ordering::Relaxed) + 1;
    if count.is_multiple_of(64) {
        progress(count);
    }
}

fn format_sql(
    files: &[SqlFile],
    mode: &Mode,
    caches: &external_cache::Caches,
    resolver: &Resolver,
    count: &(dyn Fn() + Sync),
) -> Outcomes {
    let outcomes = crate::tools::largest_first(
        files,
        |(path, ..)| path,
        |(path, rel, tool)| {
            count();
            let Some(_working) = rasp_crash::working(tool.name(), path) else {
                return Some(given_up(tool.name(), path, rel, mode));
            };
            external_with(caches, *tool, path, rel, resolver, mode)
        },
    );
    let outcomes = outcomes.into_iter().flatten();
    outcomes.map(|outcome| (outcome, None)).collect()
}

fn split_batched(files: Files) -> (Files, Vec<(crate::tools::Formatter, Files)>) {
    let mut rest = files;
    let mut groups = Vec::new();
    for tool in crate::tools::BATCHED {
        let batch: Files;
        (batch, rest) = rest
            .into_iter()
            .partition(|(_, _, kind)| *kind == Kind::External(tool));
        if !batch.is_empty() {
            groups.push((tool, batch));
        }
    }
    (rest, groups)
}

fn format_batch(
    tool: crate::tools::Formatter,
    files: &[(PathBuf, String, Kind)],
    mode: &Mode,
    caches: &external_cache::Caches,
    resolver: &Resolver,
) -> Outcomes {
    let mut outcomes = Vec::new();
    let mut homes: Vec<(Arc<crate::config::Home>, Files)> = Vec::new();
    for file in files {
        match resolver.home(&file.0) {
            Ok(home) => match homes.iter_mut().find(|(seen, _)| Arc::ptr_eq(seen, &home)) {
                Some((_, batch)) => batch.push(file.clone()),
                None => homes.push((home, vec![file.clone()])),
            },
            Err(error) => outcomes.push((
                FileOutcome::Failed(Failed {
                    path: file.1.clone(),
                    message: format!("{error:#}"),
                    missing: None,
                    unread: false,
                }),
                None,
            )),
        }
    }
    for (home, batch) in &homes {
        outcomes.extend(format_home_batch(
            tool,
            batch,
            mode,
            caches,
            &home.config.fmt,
        ));
    }
    outcomes
}

fn format_home_batch(
    tool: crate::tools::Formatter,
    files: &[(PathBuf, String, Kind)],
    mode: &Mode,
    caches: &external_cache::Caches,
    config: &crate::config::FmtConfig,
) -> Outcomes {
    let looked_up: Vec<Looked<'_>> = files
        .par_iter()
        .filter_map(|(path, rel, _)| look_up(tool, path, rel, mode, caches, config))
        .collect();
    let mut outcomes = Vec::new();
    let mut active = Vec::with_capacity(files.len());
    for found in looked_up {
        match found {
            Looked::Known(outcome) => outcomes.push((outcome, None)),
            Looked::Open(file) => active.push(file),
        }
    }
    while !active.is_empty() {
        let sources: Vec<(&Path, &str)> = active
            .iter()
            .map(|file| (file.path, file.passes.latest()))
            .collect();
        let results = match crate::tools::format_all(tool, &sources, config) {
            Ok(results) if results.len() == active.len() => results,
            Ok(_) => active
                .iter()
                .map(|_| Err(anyhow::anyhow!("the formatter returned no result")))
                .collect(),
            Err(error) => {
                outcomes.extend(
                    active
                        .iter()
                        .map(|file| (FileOutcome::external_error(file.rel, tool, &error), None)),
                );
                break;
            }
        };
        let stepped: Vec<Looked<'_>> = active
            .into_par_iter()
            .zip(results)
            .map(|(mut file, output)| {
                let _working = rasp_crash::working(tool.name(), file.path);
                let settled = file
                    .passes
                    .step_with(output)
                    .or_else(|error| LeftAlone::settled(error).map(Some));
                match settled {
                    Ok(Some(settled)) => {
                        let text = file.passes.original();
                        caches.store(tool, file.path, file.pending, text, &settled);
                        Looked::Known(finish(
                            file.path,
                            file.rel,
                            text,
                            &settled,
                            mode,
                            &external_printer(tool, file.path, config),
                        ))
                    }
                    Ok(None) => Looked::Open(file),
                    Err(error) => {
                        Looked::Known(FileOutcome::external_error(file.rel, tool, &error))
                    }
                }
            })
            .collect();
        let mut open = Vec::new();
        for file in stepped {
            match file {
                Looked::Known(outcome) => outcomes.push((outcome, None)),
                Looked::Open(file) => open.push(file),
            }
        }
        active = open;
    }
    outcomes
}

const WRITTEN: &str = "formatted";

fn clean(path: &Path, rel: &str, mode: &Mode) -> FileOutcome {
    let before = rasp_crash::kept(WRITTEN, path)
        .filter(|_| mode.saves.is_some())
        .and_then(|lines| lines.split_once(' '))
        .and_then(|(added, removed)| Some((added.parse().ok()?, removed.parse().ok()?)));
    before.map_or(FileOutcome::Clean, |(added, removed)| {
        FileOutcome::Changed(Changed {
            path: rel.to_owned(),
            added,
            removed,
            diff: None,
            kept: None,
        })
    })
}

struct Unsettled<'a> {
    path: &'a Path,
    rel: &'a str,
    passes: Passes,
    pending: Option<Pending>,
}

enum Looked<'a> {
    Known(FileOutcome),
    Open(Unsettled<'a>),
}

fn look_up<'a>(
    tool: crate::tools::Formatter,
    path: &'a Path,
    rel: &'a str,
    mode: &Mode,
    caches: &external_cache::Caches,
    config: &crate::config::FmtConfig,
) -> Option<Looked<'a>> {
    if engine::skip_by_name(rel) {
        return None;
    }
    let Some(_working) = rasp_crash::working(tool.name(), path) else {
        return Some(Looked::Known(given_up(tool.name(), path, rel, mode)));
    };
    let (settled, pending, bytes) = match caches.lookup(tool, path, rel) {
        Found::Clean => return Some(Looked::Known(clean(path, rel, mode))),
        Found::Known(settled, bytes) => (Some(settled), None, Some(bytes)),
        Found::New(pending, bytes) => (None, pending, bytes),
    };
    let Some(text) = source(tool, bytes) else {
        return Some(Looked::Known(FileOutcome::unread(path, rel)));
    };
    if let Some(settled) = settled {
        let printer = external_printer(tool, path, config);
        let outcome = finish(path, rel, &text, &settled, mode, &printer);
        return Some(Looked::Known(outcome));
    }
    Some(Looked::Open(Unsettled {
        path,
        rel,
        passes: Passes::new(&text),
        pending,
    }))
}

fn kept(rel: &str, reason: &str, mode: &Mode) -> FileOutcome {
    if mode.saves.is_some() {
        return FileOutcome::Skipped(Skipped::new(rel, reason));
    }
    unchecked(rel, reason)
}

fn unchecked(rel: &str, reason: &str) -> FileOutcome {
    FileOutcome::Failed(Failed {
        path: rel.to_owned(),
        message: stable::unchecked(reason),
        missing: None,
        unread: false,
    })
}

fn finish(
    path: &Path,
    rel: &str,
    text: &str,
    settled: &Settled,
    mode: &Mode,
    printer: &Printer<impl Fn(&str) -> Result<String>>,
) -> FileOutcome {
    let formatted = match settled {
        Settled::Clean => return clean(path, rel, mode),
        Settled::Never if mode.saves.is_none() => return unchecked(rel, &stable::never()),
        Settled::Never => {
            return FileOutcome::Skipped(Skipped::new(rel, stable::never()));
        }
        Settled::LeftAlone(reason) => {
            return FileOutcome::Skipped(Skipped::new(rel, reason));
        }
        Settled::Left(reason) => return kept(rel, reason, mode),
        Settled::Becomes { text, .. } => text,
    };
    let formatted = match chosen_lines(path, text, formatted, mode.range, printer) {
        Ok(formatted) => formatted,
        Err(error) => {
            return match error.downcast::<Left>() {
                Ok(Left(reason)) => kept(rel, &reason, mode),
                Err(error) => FileOutcome::Failed(Failed::external(rel, &error)),
            };
        }
    };
    if formatted == text {
        clean(path, rel, mode)
    } else {
        changed(path, rel, text, &formatted, mode)
    }
}

fn changed(path: &Path, rel: &str, text: &str, formatted: &str, mode: &Mode) -> FileOutcome {
    let layout = crate::keep::Change::Layout;
    let kept = crate::keep::refused(path, text, formatted, layout);
    if let Some(keep) = kept {
        crate::keep::note_left(path, keep);
        if mode.saves.is_some() {
            return FileOutcome::Kept;
        }
    }
    let changes = rasp_diff::count(text, formatted);
    if let Some(saves) = &mode.saves {
        let file = path.to_path_buf();
        let lines = format!("{} {}", changes.added, changes.removed);
        saves.update_and(path, text, formatted, move || {
            rasp_crash::keep(WRITTEN, &file, lines);
        });
    }
    FileOutcome::Changed(Changed {
        path: rel.to_owned(),
        added: changes.added,
        removed: changes.removed,
        diff: (mode.diff && kept.is_none()).then(|| unified_diff(rel, text, formatted)),
        kept: kept.map(Keep::note),
    })
}

#[cfg(feature = "js")]
#[cfg(test)]
#[expect(clippy::string_slice, reason = "a wrong cut has to fail the test")]
mod fuzz;
#[cfg(test)]
mod tests;
