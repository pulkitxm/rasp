use std::collections::HashSet;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anyhow::{Result, anyhow, bail};
use oxc_allocator::Allocator;
use oxc_diagnostics::OxcDiagnostic;
use oxc_formatter::{
    CssInJsTemplate, ExpressionLayout, ExpressionRoot, HtmlInJsTemplate, JsEmbeddedIn,
    JsFormatOptions, JsRoot, JsxMarkup, MarkdownInJsTemplate, ProgramLayout, ProgramSemicolons,
    Source, SourceType, StatementCheck,
};
use oxc_formatter_core::spec::split_bom;
use oxc_formatter_core::spec::{parse_front_matter, parse_page_front_matter};
use oxc_formatter_core::{
    DispatchRequest, DispatchResponse, EmbeddedError, EmbeddedIr, FormatContext, FormatDispatcher,
    FormatSession, Formatted, InputKind, Printed, SessionServices,
};
use oxc_formatter_css::{CssEmbeddedIn, CssFormatOptions, CssVariant};
use oxc_formatter_graphql::GraphqlFormatOptions;
use oxc_formatter_htmlish::{
    AstroExpressionPosition, CssInHtmlStyleAttribute, HtmlishEmbeddedIn, HtmlishFormatOptions,
    HtmlishVariant, JsInAngularTemplate, JsInAstroExpression, JsInAstroFrontmatter,
    JsInHtmlEventHandler, JsInVueTemplate,
};
use oxc_formatter_json::{JsonFormatOptions, JsonVariant};
use oxc_formatter_markdown::{MarkdownFormatOptions, XxxInMarkdownCodeBlock, mdx};
use oxc_formatter_toml::TomlFormatOptions;
use oxc_formatter_yaml::YamlFormatOptions;

use super::block::{Own, Place};
use super::depth::{Syntax, is_too_deep};
use super::mdx::Lines;
use super::options::{EndOfLine, Options};
use super::template;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Language {
    Js(SourceType),
    Css(CssVariant),
    Json(JsonVariant),
    Yaml,
    Markdown,
    Mdx,
    Toml,
    Graphql,
    Html(HtmlishVariant),
}

impl Language {
    pub(crate) fn embedded(name: &str) -> Option<Self> {
        let js = |ext| SourceType::from_extension(ext).ok().map(Self::Js);
        Some(match name {
            "javascript" | "js" | "node" | "_js" | "bones" | "es" | "es6" | "gs" | "jake"
            | "jsb" | "jscad" | "jsfl" | "jslib" | "jsm" | "jspre" | "jss" | "njs" | "pac"
            | "sjs" | "ssjs" | "xsjs" | "xsjslib" | "start.frag" | "end.frag" | "wxs" => {
                return js("js");
            }
            "jsx" => return js("jsx"),
            "typescript" | "ts" | "angular-ts" => return js("ts"),
            "tsx" | "typescriptreact" => return js("tsx"),
            "json.stringify" | "geojson" | "jsonl" | "sarif" | "topojson" | "importmap" => {
                Self::Json(JsonVariant::JsonStringify)
            }
            "json" | "4DForm" | "4DProject" | "avsc" | "gltf" | "har" | "ice"
            | "JSON-tmLanguage" | "json.example" | "mcmeta" | "slnlaunch" | "tact" | "tfstate"
            | "tfstate.backup" | "webapp" | "webmanifest" | "yy" | "yyp" => {
                Self::Json(JsonVariant::Json)
            }
            "jsonc"
            | "code-snippets"
            | "code-workspace"
            | "hujson"
            | "sublime-build"
            | "sublime-color-scheme"
            | "sublime-commands"
            | "sublime-completions"
            | "sublime-keymap"
            | "sublime-macro"
            | "sublime-menu"
            | "sublime-mousemap"
            | "sublime-project"
            | "sublime-settings"
            | "sublime-theme"
            | "sublime-workspace"
            | "sublime_metrics"
            | "sublime_session" => Self::Json(JsonVariant::Jsonc),
            "json5" => Self::Json(JsonVariant::Json5),
            "css" | "postcss" | "pcss" | "wxss" => Self::Css(CssVariant::Css),
            "scss" => Self::Css(CssVariant::Scss),
            "less" | "less-css" => Self::Css(CssVariant::Less),
            "yaml" | "yml" | "mir" | "reek" | "rviz" | "sublime-syntax" | "syntax"
            | "yaml-tmlanguage" | "yaml.sed" | "yml.mysql" => Self::Yaml,
            "markdown" | "md" | "pandoc" | "livemd" | "mdown" | "mdwn" | "mkd" | "mkdn"
            | "mkdown" | "ronn" | "scd" | "workbook" => Self::Markdown,
            "graphql" | "gql" | "graphqls" => Self::Graphql,
            "html" | "hta" | "htm" | "html.hl" | "inc" | "xht" => Self::Html(HtmlishVariant::Html),
            "angular-html" | "angular" | "xhtml" | "component.html" => {
                Self::Html(HtmlishVariant::Angular)
            }
            "vue" => Self::Html(HtmlishVariant::Vue),
            "astro" => Self::Html(HtmlishVariant::Astro),
            other => return SourceType::from_extension(other).ok().map(Self::Js),
        })
    }

    fn syntax(self) -> Syntax {
        match self {
            Self::Js(source_type) => Syntax::Script {
                jsx: source_type.is_jsx(),
            },
            Self::Json(_) => Syntax::Script { jsx: false },
            Self::Css(_) => Syntax::Css,
            Self::Yaml => Syntax::Yaml,
            Self::Markdown => Syntax::Markdown,
            Self::Mdx => Syntax::Mdx,
            Self::Toml => Syntax::Toml,
            Self::Graphql => Syntax::Graphql,
            Self::Html(HtmlishVariant::Astro) => Syntax::Astro,
            Self::Html(HtmlishVariant::Vue) => Syntax::Vue,
            Self::Html(variant) => Syntax::Markup {
                expressions: !matches!(variant, HtmlishVariant::Html | HtmlishVariant::Xhtml),
            },
        }
    }
}

#[derive(Debug)]
pub(crate) struct Settings {
    line_ending: &'static str,
    pub(super) js: JsFormatOptions,
    js_fragment: JsFormatOptions,
    css: [CssFormatOptions; 3],
    json: [JsonFormatOptions; 4],
    yaml: YamlFormatOptions,
    markdown: MarkdownFormatOptions,
    toml: TomlFormatOptions,
    graphql: GraphqlFormatOptions,
    htmlish: HtmlishFormatOptions,
    embedded: bool,
    lost_sign: Mutex<Option<LostSign>>,
}

#[derive(Debug)]
struct LostSign {
    error: String,
    address: usize,
}

impl Settings {
    pub(crate) fn new(options: &Options, text: &str) -> Self {
        let core = options.core(options.line_ending_for(text));
        let js = options.js(core);
        Self {
            line_ending: match options.line_ending_for(text) {
                EndOfLine::Crlf => "\r\n",
                EndOfLine::Cr => "\r",
                _ => "\n",
            },
            js_fragment: js.clone(),
            js,
            css: [CssVariant::Css, CssVariant::Scss, CssVariant::Less]
                .map(|v| options.css(core, v)),
            json: [
                JsonVariant::Json,
                JsonVariant::Jsonc,
                JsonVariant::Json5,
                JsonVariant::JsonStringify,
            ]
            .map(|v| options.json(core, v)),
            yaml: options.yaml(core),
            markdown: options.markdown(core),
            toml: options.toml(core),
            graphql: options.graphql(core),
            htmlish: options.htmlish(core),
            embedded: options.embedded_formatting(),
            lost_sign: Mutex::default(),
        }
    }

    fn swap_lost_sign(&self, lost: Option<LostSign>) -> Option<LostSign> {
        let mut noted = self
            .lost_sign
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut noted, lost)
    }

    pub(super) fn note_lost_sign(&self, error: &OxcDiagnostic, styles: &str) {
        if oxc_formatter_css::is_lost_sign(error) {
            let lost = LostSign {
                error: error.to_string(),
                address: styles.trim_start().as_ptr().addr(),
            };
            let first = self.swap_lost_sign(None).unwrap_or(lost);
            drop(self.swap_lost_sign(Some(first)));
        }
    }

    pub(super) fn refuse_lost_sign(&self, text: &str) -> Result<()> {
        let Some(LostSign { error, address }) = self.swap_lost_sign(None) else {
            return Ok(());
        };
        let before = address
            .checked_sub(text.as_ptr().addr())
            .and_then(|start| text.get(..start));
        let line = before.map_or_else(String::new, |before| {
            format!(" on line {}", before.matches('\n').count() + 1)
        });
        Err(anyhow!("in the styles{line}: {error}"))
    }

    pub(super) const fn css_options(&self, variant: CssVariant) -> CssFormatOptions {
        match variant {
            CssVariant::Css => self.css[0],
            CssVariant::Scss => self.css[1],
            CssVariant::Less => self.css[2],
        }
    }

    pub(super) const fn json_options(&self, variant: JsonVariant) -> JsonFormatOptions {
        match variant {
            JsonVariant::Json => self.json[0],
            JsonVariant::Jsonc => self.json[1],
            JsonVariant::Json5 => self.json[2],
            JsonVariant::JsonStringify => self.json[3],
        }
    }

    fn htmlish_options(&self, variant: HtmlishVariant) -> HtmlishFormatOptions {
        HtmlishFormatOptions {
            variant,
            ..self.htmlish.clone()
        }
    }
}

pub(crate) fn verbatim_lines(markdown: &str, stays: &dyn Fn(&str) -> bool) -> Vec<Range<usize>> {
    let allocator = Allocator::default();
    oxc_formatter_markdown::parse_for_format(&allocator, markdown)
        .map_or_default(|parsed| parsed.verbatim_lines(stays))
}

pub(crate) fn format(options: &Options, language: Language, text: &str) -> Result<String> {
    if language == Language::Mdx {
        return super::mdx::format(
            text,
            &|text, markup| format_mdx(&Arc::new(Settings::new(options, text)), text, markup),
            &|language, code, lines| {
                let print_width = match lines {
                    Lines::AsSet => options.print_width,
                    Lines::Shortest => Some(1),
                };
                let options = Options {
                    print_width,
                    ..*options
                };
                format(&options, language, code).ok()
            },
        );
    }
    let mut settings = Settings::new(options, text);
    settings.js.arrow_type_parameter_comma =
        matches!(language, Language::Html(variant) if variant != HtmlishVariant::Astro);
    settings.js_fragment.arrow_type_parameter_comma = settings.js.arrow_type_parameter_comma;
    let settings = Arc::new(settings);
    let formatted = format_with(&settings, language, text)?;
    settings.refuse_lost_sign(text)?;
    Ok(formatted)
}

fn changes_meaning(settings: &Arc<Settings>, code: mdx::MdxCode, text: &str) -> bool {
    let part = match code {
        mdx::MdxCode::Jsx | mdx::MdxCode::Esm => return false,
        mdx::MdxCode::CheckedEsm => Some(text),
        mdx::MdxCode::CheckedJsx => text
            .strip_prefix(&format!("<{}>", mdx::JSX_ROOT))
            .and_then(|jsx| jsx.strip_suffix(&format!("</{}>", mdx::JSX_ROOT))),
    };
    !part.is_some_and(|part| {
        format_mdx(settings, part, mdx::Markup::Formatted)
            .and_then(|formatted| {
                super::mdx::check(part, &formatted, &|language, code, _| {
                    format_with(settings, language, code).ok()
                })
            })
            .is_ok()
    })
}

pub(super) fn session<'a>(
    settings: &Arc<Settings>,
    refused: &Refused,
    allocator: &'a Allocator,
) -> FormatSession<'a> {
    session_noting(settings, refused, allocator, &Broken::default())
}

fn session_noting<'a>(
    settings: &Arc<Settings>,
    refused: &Refused,
    allocator: &'a Allocator,
    broken: &Broken,
) -> FormatSession<'a> {
    FormatSession::with_services(
        allocator,
        InputKind::PhysicalFile,
        SessionServices {
            dispatcher: Some(dispatcher(
                Arc::clone(settings),
                refused.clone(),
                Arc::clone(broken),
            )),
            string_embedder: None,
            tailwind_sorter: None,
            embedded_languages_off: !settings.embedded,
        },
    )
}

fn format_mdx(settings: &Arc<Settings>, text: &str, markup: mdx::Markup) -> Result<String> {
    if text.trim().is_empty() {
        return Ok(String::new());
    }
    let allocator = Allocator::default();
    let refused = Refused::default();
    let session = session(settings, &refused, &allocator);
    let formatted = mdx::format_with_session(&session, text, settings.markdown, markup);
    refused.into_result(text)?;
    print(formatted.map_err(super::mdx::kept)?).map_err(|error| anyhow!(describe(&error, text)))
}

fn format_js(
    settings: &Settings,
    session: &FormatSession<'_>,
    text: &str,
    source_type: SourceType,
) -> Result<String, OxcDiagnostic> {
    let is_flow = source_type.is_javascript() && has_flow_pragma(text);
    let source_type = if is_flow {
        source_type.with_typescript(true).with_jsx(true)
    } else {
        source_type
    };
    let format = |source_type| {
        let source = Source::from_str(text, source_type, session.allocator());
        let options = JsFormatOptions {
            flow_types: is_flow,
            ..settings.js.clone()
        };
        let formatted = oxc_formatter::format_with_session(session, source, options).result?;
        let statements = StatementCheck::new(&formatted, text, source_type);
        let printed = print(formatted)?;
        statements.check(&printed)?;
        Ok(printed)
    };
    let result = format(source_type);
    let result = if source_type.is_commonjs() {
        result.or_else(|error| format(source_type.with_module(true)).map_err(|_| error))
    } else {
        result
    };
    if is_flow {
        result.map_err(|error| unread_flow(&error))
    } else {
        result
    }
}

fn keeps_toml_errors(text: &str, formatted: String) -> Result<String, OxcDiagnostic> {
    let error = |text: &str| toml::from_str::<toml::Table>(text).err();
    if formatted == text {
        return Ok(formatted);
    }
    match error(text) {
        Some(broken) if error(&formatted).is_none() => {
            let at = broken.span().unwrap_or_default();
            let start = u32::try_from(at.start).unwrap_or_default();
            let message = broken.message().trim_end().to_owned();
            Err(OxcDiagnostic::error(message).with_label(oxc_span::Span::empty(start)))
        }
        _ => Ok(formatted),
    }
}

fn format_with(settings: &Arc<Settings>, language: Language, text: &str) -> Result<String> {
    let blank = |c: char| match language {
        Language::Js(_) | Language::Mdx => c.is_whitespace(),
        Language::Html(_) => c.is_ascii_whitespace() || c == '\u{feff}',
        Language::Toml => matches!(c, ' ' | '\t' | '\r' | '\n'),
        _ => c.is_ascii_whitespace(),
    };
    if text.trim_matches(blank).is_empty() {
        let has_a_mark = matches!(language, Language::Html(_)) && text.starts_with('\u{feff}');
        return Ok(if has_a_mark { "\u{feff}" } else { "" }.to_owned());
    }
    if matches!(language, Language::Js(_))
        && let (true, text) = split_bom(text)
    {
        let formatted = format_with(settings, language, text)?;
        return Ok(format!("\u{feff}{formatted}"));
    }
    if matches!(language, Language::Html(HtmlishVariant::Astro))
        && let Some((above, rest)) = super::block::above_front(text)
    {
        let alone = super::block::blanked(above) + rest;
        let formatted = format_with(settings, language, &alone)?;
        let line_ending = settings.line_ending;
        let above = above
            .trim()
            .replace("\r\n", "\n")
            .replace('\n', line_ending);
        return Ok(format!("{above}{line_ending}{formatted}"));
    }
    let allocator = Allocator::default();
    let refused = Refused::default();
    let broken = Broken::default();
    let session = || session_noting(settings, &refused, &allocator, &broken);
    let result = match language {
        Language::Js(source_type) => format_js(settings, &session(), text, source_type),
        Language::Json(variant) => {
            oxc_formatter_json::format(&allocator, text, settings.json_options(variant))
                .map_err(|error| in_words_of_json(&error))
                .and_then(print)
        }
        Language::Css(variant) => {
            let options = settings.css_options(variant);
            let keeps_all = !options.sort_tailwindcss
                && parse_front_matter(text.trim_start_matches('\u{feff}')).is_none();
            oxc_formatter_css::format_with_session(&session(), text, options)
                .and_then(print)
                .and_then(|styles| {
                    if keeps_all {
                        oxc_formatter_css::keeps_signs(text, &styles)?;
                    }
                    Ok(styles)
                })
        }
        Language::Yaml => {
            oxc_formatter_yaml::format(&allocator, text, settings.yaml).and_then(print)
        }
        Language::Markdown => {
            oxc_formatter_markdown::format_with_session(&session(), text, settings.markdown)
                .and_then(print)
        }
        Language::Mdx => return format_mdx(settings, text, mdx::Markup::Formatted),
        Language::Toml => {
            let formatted = oxc_formatter_toml::format(&allocator, text, settings.toml);
            formatted
                .and_then(print)
                .and_then(|new| keeps_toml_errors(text, new))
        }
        Language::Graphql => {
            oxc_formatter_graphql::format(&allocator, text, settings.graphql).and_then(print)
        }
        Language::Html(variant) => oxc_formatter_htmlish::format_with_session(
            &session(),
            text,
            settings.htmlish_options(variant),
        )
        .and_then(print)
        .and_then(|page| {
            let has_front_matter =
                |text: &str| parse_page_front_matter(text.trim_start_matches('\u{feff}')).is_some();
            let is_page = variant != HtmlishVariant::Astro;
            let printed = page.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
            if is_page && has_front_matter(printed) && !has_front_matter(text) {
                return Err(OxcDiagnostic::error(
                    "the text at the start would read as front matter",
                ));
            }
            Ok(page)
        }),
    };
    settings.refuse_lost_sign(text)?;
    refused.into_result(text)?;
    let formatted = result.map_err(|error| anyhow!(describe(&error, text)))?;
    if matches!(
        language,
        Language::Html(HtmlishVariant::Vue | HtmlishVariant::Astro)
    ) && let Some(message) = first_broken(&broken, text)
    {
        bail!("{message}");
    }
    Ok(formatted)
}

type Broken = Arc<BrokenBlocks>;

#[derive(Default)]
struct BrokenBlocks {
    found: Mutex<Vec<BrokenBlock>>,
    depth: AtomicUsize,
}

struct BrokenBlock {
    error: OxcDiagnostic,
    code: String,
}

impl BrokenBlock {
    fn message(&self, own: &Own<'_>, text: &str) -> Option<String> {
        match (own.place(&self.code), offset(&self.error)) {
            (Place::Elsewhere, _) => None,
            (Place::At(start), Some(offset)) => {
                Some(located(&self.error.message, start + offset, text))
            }
            _ => Some(self.error.message.to_string()),
        }
    }
}

fn note_broken(broken: &BrokenBlocks, error: &OxcDiagnostic, code: &str) {
    broken
        .found
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(BrokenBlock {
            error: error.clone(),
            code: code.to_owned(),
        });
}

fn first_broken(broken: &BrokenBlocks, text: &str) -> Option<String> {
    let blocks = std::mem::take(&mut *broken.found.lock().unwrap_or_else(PoisonError::into_inner));
    if blocks.is_empty() {
        return None;
    }
    let text = text.replace("\r\n", "\n");
    let own = Own::of(&text);
    let mut known = HashSet::new();
    blocks
        .iter()
        .filter(|block| known.insert(block.code.as_str()))
        .find_map(|block| block.message(&own, &text))
}

fn is_block(request: &DispatchRequest<'_, '_>, language: Language) -> bool {
    let is_code = match language {
        Language::Js(_) | Language::Css(_) => true,
        Language::Json(_) => !request.text.trim().is_empty(),
        _ => false,
    };
    is_code
        && (request.parent_context.is_none()
            || request
                .parent_context_as::<JsInAstroFrontmatter>()
                .is_some())
}

#[derive(Clone, Default)]
pub(super) struct Refused(Arc<OnceLock<(OxcDiagnostic, String)>>);

impl Refused {
    pub(super) fn note(&self, error: &EmbeddedError, code: &str) {
        if let EmbeddedError::Unformattable(error) = error
            && StatementCheck::is_refusal(error)
        {
            let _ = self.0.get_or_init(|| (error.clone(), code.to_owned()));
        }
    }

    pub(super) fn into_result(self, text: &str) -> Result<()> {
        let Some((error, code)) = self.0.get() else {
            return Ok(());
        };
        let mut places = text.match_indices(code.as_str());
        if let (Some((start, _)), None) = (places.next(), places.next()) {
            let offset = offset(error).unwrap_or_default();
            bail!("{}", located(&error.message, start + offset, text));
        }
        bail!("{} of embedded code", describe(error, code))
    }
}

fn body_start(text: &str) -> usize {
    if text.starts_with("#!") {
        text.find('\n').unwrap_or(text.len())
    } else {
        0
    }
}

fn header(text: &str) -> &str {
    let body = text.get(body_start(text)..).unwrap_or_default();
    let mut end = 0;
    loop {
        let rest = body.get(end..).unwrap_or_default();
        let trimmed = rest.trim_start();
        end += rest.len() - trimmed.len();
        if let Some(line) = trimmed.strip_prefix("//") {
            end += 2 + line.find('\n').unwrap_or(line.len());
        } else if let Some(block) = trimmed.strip_prefix("/*") {
            end += 2 + block.find("*/").map_or(block.len(), |at| at + 2);
        } else {
            return body.get(..end).unwrap_or_default();
        }
    }
}

fn in_words_of_json(error: &OxcDiagnostic) -> OxcDiagnostic {
    let found = if error.message.starts_with("Parenthesized expressions") {
        Some("`,`")
    } else {
        error.message.strip_prefix("Expected `,` or `)` but found ")
    };
    let Some(found) = found else {
        return error.clone();
    };
    let message = format!("Expected the end of the file but found {found}");
    OxcDiagnostic::error(message).with_labels(error.labels.to_vec())
}

fn unread_flow(error: &OxcDiagnostic) -> OxcDiagnostic {
    let message = format!("Flow is only partly supported: {}", error.message);
    OxcDiagnostic::error(message).with_labels(error.labels.to_vec())
}

pub(super) fn has_flow_pragma(text: &str) -> bool {
    let header = header(text);
    header.match_indices('@').any(|(at, _)| {
        let after = header.get(at + 1..).unwrap_or_default();
        let after = after.strip_prefix("no").unwrap_or(after);
        after.strip_prefix("flow").is_some_and(|rest| {
            !rest
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        })
    })
}

fn describe(error: &OxcDiagnostic, text: &str) -> String {
    offset(error).map_or_else(
        || error.message.to_string(),
        |offset| located(&error.message, offset, text),
    )
}

fn offset(error: &OxcDiagnostic) -> Option<usize> {
    let label = error.labels.iter().next()?;
    Some(usize::try_from(label.offset()).unwrap_or(usize::MAX))
}

pub(super) fn located(message: &str, offset: usize, text: &str) -> String {
    let before = text
        .as_bytes()
        .get(..offset.min(text.len()))
        .unwrap_or_default();
    let line = memchr::memchr_iter(b'\n', before).count() + 1;
    let line_start = memchr::memrchr(b'\n', before).map_or(0, |at| at + 1);
    let on_line = before.get(line_start..).unwrap_or_default();
    let column = String::from_utf8_lossy(on_line).chars().count() + 1;
    format!("{message} at {line}:{column}")
}

fn print<C: FormatContext>(formatted: Formatted<'_, C>) -> Result<String, OxcDiagnostic> {
    formatted
        .print()
        .map(Printed::into_code)
        .map_err(|error| OxcDiagnostic::error(format!("failed to print: {error}")))
}

fn dispatcher(settings: Arc<Settings>, refused: Refused, broken: Broken) -> FormatDispatcher {
    Arc::new(move |session, request| {
        let depth = broken.depth.fetch_add(1, Ordering::Relaxed);
        let own = (depth == 0).then_some(&broken);
        let response = dispatch(&settings, &refused, own.map(Arc::as_ref), session, &request);
        _ = broken.depth.fetch_sub(1, Ordering::Relaxed);
        Ok(response)
    })
}

fn js_ir<'a>(
    settings: &Settings,
    session: &FormatSession<'a>,
    request: &DispatchRequest<'a, '_>,
    source_type: SourceType,
) -> Result<EmbeddedIr<'a>, EmbeddedError> {
    let text = request.text;
    let (root, embedded_in) = js_root_of(request);
    let is_script = matches!(
        root,
        JsRoot::Program {
            layout: ProgramLayout::Bare,
            ..
        }
    );
    let is_handler = request
        .parent_context_as::<JsInHtmlEventHandler>()
        .is_some();
    if is_handler && holds_comment_mark(text) {
        return Err(OxcDiagnostic::error("an HTML comment in an event handler").into());
    }
    let (source_type, options) = if is_script {
        (source_type, &settings.js)
    } else {
        (
            without_html_comments(source_type, text),
            &settings.js_fragment,
        )
    };
    let format = |source_type| {
        oxc_formatter::format_to_ir(
            session,
            text,
            source_type,
            options.clone(),
            root,
            embedded_in,
            request.preformatted,
        )
    };
    let casts_types = source_type.is_typescript()
        && source_type.is_jsx()
        && is_block(request, Language::Js(source_type));
    format(source_type).or_else(|error| {
        if casts_types {
            format(SourceType::ts()).map_err(|plain| further(error, plain))
        } else {
            Err(error)
        }
    })
}

fn further(one: EmbeddedError, other: EmbeddedError) -> EmbeddedError {
    let place = |error: &EmbeddedError| match error {
        EmbeddedError::Syntax(error) | EmbeddedError::Unformattable(error) => offset(error),
    };
    if place(&other) > place(&one) {
        other
    } else {
        one
    }
}

fn dispatch<'a>(
    settings: &Arc<Settings>,
    refused: &Refused,
    broken: Option<&BrokenBlocks>,
    session: &FormatSession<'a>,
    request: &DispatchRequest<'a, '_>,
) -> DispatchResponse<'a> {
    let in_script = request.parent_context_as::<HtmlInJsTemplate>().is_some()
        || request
            .parent_context_as::<MarkdownInJsTemplate>()
            .is_some();
    if !in_script {
        return dispatch_part(settings, refused, broken, session, request);
    }
    let noted = settings.swap_lost_sign(None);
    let response = dispatch_part(settings, refused, broken, session, request);
    let lost = settings.swap_lost_sign(noted);
    if lost.is_some() {
        DispatchResponse::PreserveOriginal
    } else {
        response
    }
}

fn dispatch_part<'a>(
    settings: &Arc<Settings>,
    refused: &Refused,
    broken: Option<&BrokenBlocks>,
    session: &FormatSession<'a>,
    request: &DispatchRequest<'a, '_>,
) -> DispatchResponse<'a> {
    let Some(language) = Language::embedded(request.language).filter(|language| match language {
        Language::Html(variant) => {
            let has_text_above = matches!(variant, HtmlishVariant::Astro)
                && super::block::above_front(request.text).is_some();
            !has_text_above && !super::server_tags::has_in(*variant, request.text)
        }
        _ => true,
    }) else {
        return DispatchResponse::PreserveOriginal;
    };
    let text = request.text;
    let reads_as_page = || {
        matches!(language, Language::Html(_))
            && ["---", "+++"]
                .iter()
                .any(|fence| text.trim_start().starts_with(fence))
            && format_with(settings, language, text).is_err()
    };
    if is_too_deep(text, language.syntax(), crate::nesting::fmt_levels())
        || reads_as_page()
        || breaks_template_tags(settings, request, language)
        || request
            .parent_context_as::<mdx::MdxCode>()
            .is_some_and(|code| changes_meaning(settings, *code, text))
    {
        return DispatchResponse::PreserveOriginal;
    }
    let ir: Result<EmbeddedIr<'a>, EmbeddedError> = match language {
        Language::Js(source_type) => js_ir(settings, session, request, source_type),
        Language::Css(variant) => {
            let (variant, embedded_in) = if request.parent_context_as::<CssInJsTemplate>().is_some()
            {
                (
                    CssVariant::Scss,
                    Some(CssEmbeddedIn::CssInJsTemplate(CssInJsTemplate::PLACEHOLDER)),
                )
            } else if request
                .parent_context_as::<CssInHtmlStyleAttribute>()
                .is_some()
            {
                (variant, Some(CssEmbeddedIn::HtmlStyleAttribute))
            } else {
                (variant, None)
            };
            oxc_formatter_css::format_to_ir(
                session,
                text,
                settings.css_options(variant),
                embedded_in,
            )
            .inspect_err(|error| settings.note_lost_sign(error, text))
            .map_err(Into::into)
        }
        Language::Yaml => {
            let text = session.allocator().alloc_str(&format!("{text}\n"));
            oxc_formatter_yaml::format_to_ir(session, text, settings.yaml).map_err(Into::into)
        }
        Language::Json(variant) => {
            oxc_formatter_json::format_to_ir(session, text, settings.json_options(variant))
                .map_err(Into::into)
        }
        Language::Markdown => {
            let in_js_template = request
                .parent_context_as::<MarkdownInJsTemplate>()
                .is_some()
                || request
                    .parent_context_as::<XxxInMarkdownCodeBlock>()
                    .is_some_and(|c| c.in_js_template);
            oxc_formatter_markdown::format_to_ir(session, text, settings.markdown, in_js_template)
                .map_err(Into::into)
        }
        Language::Mdx => return DispatchResponse::PreserveOriginal,
        Language::Toml => {
            oxc_formatter_toml::format_to_ir(session, text, settings.toml).map_err(Into::into)
        }
        Language::Graphql => {
            oxc_formatter_graphql::format_to_ir(session, text, settings.graphql).map_err(Into::into)
        }
        Language::Html(variant) => {
            let in_js =
                request
                    .parent_context_as::<HtmlInJsTemplate>()
                    .map(|c| HtmlishEmbeddedIn {
                        indent_multiple_roots: c.indent_multiple_roots,
                        placeholder: Some(HtmlInJsTemplate::PLACEHOLDER),
                        names_ignore_case: c.names_ignore_case,
                    });
            let in_html = || {
                request
                    .parent_context_as::<HtmlishEmbeddedIn>()
                    .map(|&c| HtmlishEmbeddedIn {
                        indent_multiple_roots: false,
                        names_ignore_case: false,
                        ..c
                    })
            };
            let embedded_in = in_js.or_else(in_html).unwrap_or_default();
            oxc_formatter_htmlish::format_to_ir(
                session,
                text,
                settings.htmlish_options(variant),
                Some(embedded_in),
            )
            .map_err(Into::into)
        }
    };
    if let Err(EmbeddedError::Syntax(error) | EmbeddedError::Unformattable(error)) = &ir
        && is_block(request, language)
        && let Some(broken) = broken
    {
        note_broken(broken, error, text);
    }
    match ir {
        Ok(embedded) => DispatchResponse::Formatted(embedded),
        Err(EmbeddedError::Syntax(error)) => DispatchResponse::SyntaxError(error),
        Err(error @ EmbeddedError::Unformattable(_)) => {
            refused.note(&error, request.text);
            DispatchResponse::PreserveOriginal
        }
    }
}

fn holds_comment_mark(code: &str) -> bool {
    let starts_a_line = |at| {
        let before = code.get(..at).unwrap_or_default();
        let breaks = ['\n', '\r', '\u{2028}', '\u{2029}'];
        let before = before.rsplit(breaks).next().unwrap_or_default().trim();
        before.is_empty() || before.ends_with("*/")
    };
    code.contains('-')
        && (code.contains("<!--")
            || memchr::memmem::find_iter(code.as_bytes(), "-->").any(starts_a_line))
}

pub(super) fn without_html_comments(source_type: SourceType, code: &str) -> SourceType {
    if holds_comment_mark(code) {
        source_type.with_module(true)
    } else {
        source_type
    }
}

fn breaks_template_tags(
    settings: &Arc<Settings>,
    request: &DispatchRequest<'_, '_>,
    language: Language,
) -> bool {
    matches!(
        language,
        Language::Html(HtmlishVariant::Html | HtmlishVariant::Xhtml)
    ) && request
        .parent_context_as::<XxxInMarkdownCodeBlock>()
        .is_some()
        && template::breaks_html(request.text, |text| format_with(settings, language, text))
}

pub(super) const fn expression(layout: ExpressionLayout) -> ExpressionRoot {
    ExpressionRoot {
        layout,
        tailwind_classes: false,
        ends_at_double_brace: false,
        reads_as_statements: false,
        in_parens: false,
        host_suffix: 0,
        vue_filters: false,
    }
}

fn js_root_of(request: &DispatchRequest<'_, '_>) -> (JsRoot, JsEmbeddedIn) {
    if let Some(&part) = request.parent_context_as::<JsInVueTemplate>() {
        return vue_root(part);
    }
    if let Some(&part) = request.parent_context_as::<JsInAngularTemplate>() {
        return angular_root(part);
    }
    if let Some(&part) = request.parent_context_as::<JsInAstroExpression>() {
        return astro_root(part);
    }
    if request
        .parent_context_as::<JsInHtmlEventHandler>()
        .is_some()
    {
        let root = JsRoot::Program {
            semicolons: ProgramSemicolons::LoneExpressionOmitted,
            layout: ProgramLayout::Indented,
        };
        return (
            root,
            JsEmbeddedIn {
                in_html_attribute: true,
                ..JsEmbeddedIn::default()
            },
        );
    }
    if matches!(
        request.parent_context_as::<mdx::MdxCode>(),
        Some(mdx::MdxCode::Jsx | mdx::MdxCode::CheckedJsx)
    ) {
        let markup = JsxMarkup {
            children: mdx::JSX_ROOT,
            in_markdown: true,
            reads_raw_text: |_| false,
            js_string_attributes: |_| false,
        };
        return (
            JsRoot::Expression(expression(ExpressionLayout::Bare)),
            JsEmbeddedIn {
                jsx_markup: Some(markup),
                ..JsEmbeddedIn::default()
            },
        );
    }
    let semicolons = if request
        .parent_context_as::<XxxInMarkdownCodeBlock>()
        .is_some()
    {
        ProgramSemicolons::LoneJsxOmitted
    } else {
        ProgramSemicolons::AsOptions
    };
    (
        JsRoot::Program {
            semicolons,
            layout: ProgramLayout::Bare,
        },
        JsEmbeddedIn {
            cuts_exports: request
                .parent_context_as::<JsInAstroFrontmatter>()
                .is_some_and(|part| part.cuts_exports),
            ..JsEmbeddedIn::default()
        },
    )
}

fn vue_root(part: JsInVueTemplate) -> (JsRoot, JsEmbeddedIn) {
    let root = match part {
        JsInVueTemplate::Interpolation => JsRoot::Expression(ExpressionRoot {
            ends_at_double_brace: true,
            vue_filters: true,
            ..expression(ExpressionLayout::Bare)
        }),
        JsInVueTemplate::Binding { tailwind_classes } => JsRoot::Expression(ExpressionRoot {
            tailwind_classes,
            vue_filters: true,
            ..expression(ExpressionLayout::Hug { literals: true })
        }),
        JsInVueTemplate::Expression {
            tailwind_classes,
            in_parens,
        } => JsRoot::Expression(ExpressionRoot {
            tailwind_classes,
            in_parens,
            ..expression(ExpressionLayout::Hug { literals: false })
        }),
        JsInVueTemplate::HandlerExpression => JsRoot::Expression(ExpressionRoot {
            reads_as_statements: true,
            in_parens: true,
            ..expression(ExpressionLayout::Hug { literals: false })
        }),
        JsInVueTemplate::ForSource => JsRoot::Expression(expression(ExpressionLayout::Group)),
        JsInVueTemplate::Handler => JsRoot::Program {
            semicolons: ProgramSemicolons::MarksStatements,
            layout: ProgramLayout::Indented,
        },
        JsInVueTemplate::ForAlias => JsRoot::FunctionParams {
            parens_when_many: true,
        },
        JsInVueTemplate::SlotProps => JsRoot::FunctionParams {
            parens_when_many: false,
        },
        JsInVueTemplate::ScriptGeneric => JsRoot::TypeParameters,
    };
    (
        root,
        JsEmbeddedIn {
            in_html_attribute: part != JsInVueTemplate::Interpolation,
            inlines_code: true,
            joins_last_line: true,
            ..JsEmbeddedIn::default()
        },
    )
}

fn angular_root(part: JsInAngularTemplate) -> (JsRoot, JsEmbeddedIn) {
    let root = match part {
        JsInAngularTemplate::Interpolation | JsInAngularTemplate::ValueInterpolation => {
            ExpressionRoot {
                ends_at_double_brace: true,
                ..expression(ExpressionLayout::Bare)
            }
        }
        JsInAngularTemplate::Binding {
            tailwind_classes, ..
        } => ExpressionRoot {
            tailwind_classes,
            host_suffix: part.suffix_len(),
            ..expression(ExpressionLayout::Hug { literals: true })
        },
        JsInAngularTemplate::AttributePiece {
            tailwind_classes, ..
        } => ExpressionRoot {
            tailwind_classes,
            ..expression(ExpressionLayout::Bare)
        },
        JsInAngularTemplate::Statement => expression(ExpressionLayout::AngularStatement),
        JsInAngularTemplate::BlockPiece { .. } => expression(ExpressionLayout::Bare),
    };
    (
        JsRoot::Expression(root),
        JsEmbeddedIn {
            in_html_attribute: part.in_html_attribute(),
            inlines_code: false,
            template_expressions_only: true,
            pipes: true,
            indents_operators: part.indents_operators(),
            ..JsEmbeddedIn::default()
        },
    )
}

fn astro_root(part: JsInAstroExpression) -> (JsRoot, JsEmbeddedIn) {
    let JsInAstroExpression {
        position,
        tailwind_classes,
    } = part;
    let embedded_in = JsEmbeddedIn {
        inlines_code: true,
        joins_last_line: position != AstroExpressionPosition::Markup,
        jsx_markup: Some(JsxMarkup {
            children: JsInAstroExpression::MARKUP_CHILDREN,
            in_markdown: false,
            reads_raw_text: JsInAstroExpression::READS_RAW_TEXT,
            js_string_attributes: JsInAstroExpression::JS_STRING_ATTRIBUTES,
        }),
        tailwind_bound_attribute: Some(JsInAstroExpression::TAILWIND_BOUND_ATTRIBUTE),
        ..JsEmbeddedIn::default()
    };
    let layout = match position {
        AstroExpressionPosition::Child => ExpressionLayout::JsxContainer { child: true },
        AstroExpressionPosition::Attribute | AstroExpressionPosition::Prop => {
            ExpressionLayout::JsxContainer { child: false }
        }
        AstroExpressionPosition::Spread => ExpressionLayout::JsxSpread,
        AstroExpressionPosition::Markup => ExpressionLayout::Bare,
        AstroExpressionPosition::Empty => return (JsRoot::EmptyJsxContainer, embedded_in),
    };
    (
        JsRoot::Expression(ExpressionRoot {
            in_parens: position.reads_as_one_value(),
            tailwind_classes,
            ..expression(layout)
        }),
        embedded_in,
    )
}
