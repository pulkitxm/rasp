use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use anyhow::{Result, anyhow, bail};
use oxc_allocator::Allocator;
use oxc_diagnostics::OxcDiagnostic;
use oxc_formatter::{
    CssInJsTemplate, ExpressionLayout, ExpressionRoot, HtmlInJsTemplate, JsEmbeddedIn,
    JsFormatOptions, JsRoot, JsxMarkup, MarkdownInJsTemplate, ProgramLayout, ProgramSemicolons,
    Source, SourceType, StatementCheck,
};
use oxc_formatter_core::{
    DispatchRequest, DispatchResponse, EmbeddedError, EmbeddedIr, FormatContext, FormatDispatcher,
    FormatSession, Formatted, InputKind, Printed, SessionServices,
};
use oxc_formatter_css::{CssEmbeddedIn, CssFormatOptions, CssVariant};
use oxc_formatter_graphql::GraphqlFormatOptions;
use oxc_formatter_htmlish::{
    AstroExpressionPosition, CssInHtmlStyleAttribute, HtmlishEmbeddedIn, HtmlishFormatOptions,
    HtmlishVariant, JsInAngularTemplate, JsInAstroExpression, JsInHtmlEventHandler,
    JsInVueTemplate,
};
use oxc_formatter_json::{JsonFormatOptions, JsonVariant};
use oxc_formatter_markdown::{MarkdownFormatOptions, XxxInMarkdownCodeBlock, mdx};
use oxc_formatter_toml::TomlFormatOptions;
use oxc_formatter_yaml::{YamlFormatContext, YamlFormatOptions};
use oxc_span::Span;

use super::depth::{Syntax, is_too_deep};
use super::options::Options;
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
            Self::Html(variant) => Syntax::Markup {
                expressions: !matches!(variant, HtmlishVariant::Html | HtmlishVariant::Xhtml),
            },
        }
    }
}

#[derive(Debug)]
pub(crate) struct Settings {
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
    kept_code: AtomicBool,
    samples: AtomicUsize,
}

impl Settings {
    pub(crate) fn new(options: &Options, text: &str) -> Self {
        let core = options.core(options.line_ending_for(text));
        let js = options.js(core);
        Self {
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
            kept_code: AtomicBool::new(false),
            samples: AtomicUsize::new(0),
        }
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

pub(crate) fn verbatim_lines(markdown: &str, is_fragment: fn(&str) -> bool) -> Vec<Range<usize>> {
    let allocator = Allocator::default();
    oxc_formatter_markdown::parse_for_format(&allocator, markdown)
        .map_or_default(|parsed| parsed.verbatim_lines(is_fragment))
}

pub(crate) fn format(options: &Options, language: Language, text: &str) -> Result<String> {
    if language == Language::Mdx {
        return super::mdx::format(
            text,
            &|text, markup| format_mdx(&Arc::new(Settings::new(options, text)), text, markup),
            &|language, code| format(options, language, code).ok(),
        );
    }
    format_component(options, language, text, &|| {})
}

pub(super) fn format_component(
    options: &Options,
    language: Language,
    text: &str,
    keeps_code: &dyn Fn(),
) -> Result<String> {
    let mut settings = Settings::new(options, text);
    settings.js.arrow_type_parameter_comma =
        matches!(language, Language::Html(variant) if variant != HtmlishVariant::Astro);
    settings.js_fragment.arrow_type_parameter_comma = settings.js.arrow_type_parameter_comma;
    let settings = Arc::new(settings);
    let formatted = format_with(&settings, language, text);
    if settings.kept_code.load(Ordering::Relaxed) {
        keeps_code();
    }
    formatted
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
                super::mdx::check(part, &formatted, &|language, code| {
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
    FormatSession::with_services(
        allocator,
        InputKind::PhysicalFile,
        SessionServices {
            dispatcher: Some(dispatcher(Arc::clone(settings), refused.clone())),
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

fn format_with(settings: &Arc<Settings>, language: Language, text: &str) -> Result<String> {
    if text.trim().is_empty() {
        return Ok(String::new());
    }
    let allocator = Allocator::default();
    let refused = Refused::default();
    let session = || session(settings, &refused, &allocator);
    let result = match language {
        Language::Js(source_type) if source_type.is_javascript() && has_flow_pragma(text) => {
            let at = u32::try_from(header_start(text)).unwrap_or(u32::MAX);
            Err(OxcDiagnostic::error("Flow is not supported").with_label(Span::new(at, at)))
        }
        Language::Js(source_type) => {
            let format = |source_type| {
                let source = Source::from_str(text, source_type, &allocator);
                oxc_formatter::format_with_session(&session(), source, settings.js.clone())
                    .result
                    .and_then(|formatted| {
                        let statements = StatementCheck::new(&formatted, text, source_type);
                        let printed = print(formatted)?;
                        statements.check(&printed)?;
                        Ok(printed)
                    })
            };
            format(source_type).or_else(|error| {
                if source_type.is_commonjs() {
                    format(source_type.with_module(true)).map_err(|_| error)
                } else {
                    Err(error)
                }
            })
        }
        Language::Json(variant) => {
            oxc_formatter_json::format(&allocator, text, settings.json_options(variant))
                .and_then(print)
        }
        Language::Css(variant) => {
            oxc_formatter_css::format_with_session(&session(), text, settings.css_options(variant))
                .and_then(print)
        }
        Language::Yaml => format_yaml(&allocator, text, settings.yaml).and_then(print),
        Language::Markdown => {
            oxc_formatter_markdown::format_with_session(&session(), text, settings.markdown)
                .and_then(print)
        }
        Language::Mdx => return format_mdx(settings, text, mdx::Markup::Formatted),
        Language::Toml => {
            oxc_formatter_toml::format(&allocator, text, settings.toml).and_then(print)
        }
        Language::Graphql => {
            oxc_formatter_graphql::format(&allocator, text, settings.graphql).and_then(print)
        }
        Language::Html(variant) => oxc_formatter_htmlish::format_with_session(
            &session(),
            text,
            settings.htmlish_options(variant),
        )
        .and_then(print),
    };
    refused.into_result(text)?;
    result.map_err(|error| anyhow!(describe(&error, text)))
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
            let offset = first_offset(error).unwrap_or_default();
            bail!("{}{}", error.message, position(text, start + offset));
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

fn header_start(text: &str) -> usize {
    let body = text.get(body_start(text)..).unwrap_or_default();
    text.len() - body.trim_start().len()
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

fn has_flow_pragma(text: &str) -> bool {
    let header = header(text);
    header.match_indices('@').any(|(at, _)| {
        let after = header.get(at + 1..).unwrap_or_default();
        let after = after.strip_prefix("no").unwrap_or(after);
        after.strip_prefix("flow").is_some_and(|rest| {
            !rest
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    })
}

fn format_yaml<'a>(
    allocator: &'a Allocator,
    text: &'a str,
    options: YamlFormatOptions,
) -> Result<Formatted<'a, YamlFormatContext<'a>>, OxcDiagnostic> {
    let first = match oxc_formatter_yaml::format(allocator, text, options) {
        Err(error) if unterminated_quote(&error).is_some() => error,
        result => return result,
    };
    let mut quote = unterminated_quote(&first);
    let mut source = text;
    while let Some(indented) = quote.and_then(|at| super::yaml_quotes::indented(source, at)) {
        source = allocator.alloc_str(&indented);
        match oxc_formatter_yaml::format(allocator, source, options) {
            Ok(formatted) => return Ok(formatted),
            Err(error) => quote = unterminated_quote(&error),
        }
    }
    Err(first)
}

fn unterminated_quote(error: &OxcDiagnostic) -> Option<usize> {
    if error.message != "Syntax error: unterminated quoted scalar" {
        return None;
    }
    usize::try_from(error.labels.iter().next()?.offset()).ok()
}

fn first_offset(error: &OxcDiagnostic) -> Option<usize> {
    let label = error.labels.iter().next()?;
    Some(usize::try_from(label.offset()).unwrap_or(usize::MAX))
}

fn position(text: &str, offset: usize) -> String {
    let before = text
        .as_bytes()
        .get(..offset.min(text.len()))
        .unwrap_or_default();
    let line = memchr::memchr_iter(b'\n', before).count() + 1;
    let column = before.len() - memchr::memrchr(b'\n', before).map_or(0, |at| at + 1) + 1;
    format!(" at {line}:{column}")
}

fn describe(error: &OxcDiagnostic, text: &str) -> String {
    let place = first_offset(error).map(|offset| position(text, offset));
    format!("{}{}", error.message, place.unwrap_or_default())
}

fn print<C: FormatContext>(formatted: Formatted<'_, C>) -> Result<String, OxcDiagnostic> {
    formatted
        .print()
        .map(Printed::into_code)
        .map_err(|error| OxcDiagnostic::error(format!("failed to print: {error}")))
}

fn dispatcher(settings: Arc<Settings>, refused: Refused) -> FormatDispatcher {
    Arc::new(move |session, request| {
        if !is_sample(&request) {
            return Ok(dispatch(&settings, &refused, session, &request));
        }
        _ = settings.samples.fetch_add(1, Ordering::Relaxed);
        let response = dispatch(&settings, &refused, session, &request);
        _ = settings.samples.fetch_sub(1, Ordering::Relaxed);
        Ok(response)
    })
}

fn is_sample(request: &DispatchRequest<'_, '_>) -> bool {
    match Language::embedded(request.language) {
        Some(Language::Markdown) => true,
        Some(Language::Html(_)) => {
            request.parent_context_as::<HtmlInJsTemplate>().is_some()
                && request.text.contains(HtmlInJsTemplate::PLACEHOLDER.0)
        }
        _ => false,
    }
}

fn css_ir<'a>(
    settings: &Settings,
    session: &FormatSession<'a>,
    request: &DispatchRequest<'a, '_>,
    variant: CssVariant,
) -> Result<EmbeddedIr<'a>, EmbeddedError> {
    let (variant, embedded_in) = if request.parent_context_as::<CssInJsTemplate>().is_some() {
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
        request.text,
        settings.css_options(variant),
        embedded_in,
    )
    .map_err(Into::into)
}

fn dispatch<'a>(
    settings: &Arc<Settings>,
    refused: &Refused,
    session: &FormatSession<'a>,
    request: &DispatchRequest<'a, '_>,
) -> DispatchResponse<'a> {
    let Some(language) = Language::embedded(request.language).filter(|language| {
        !(matches!(language, Language::Html(_)) && super::server_tags::has(request.text, true))
    }) else {
        return DispatchResponse::PreserveOriginal;
    };
    let text = request.text;
    if is_too_deep(text, language.syntax())
        || breaks_template_tags(settings, request, language)
        || request
            .parent_context_as::<mdx::MdxCode>()
            .is_some_and(|code| changes_meaning(settings, *code, text))
    {
        return DispatchResponse::PreserveOriginal;
    }
    let ir: Result<EmbeddedIr<'a>, EmbeddedError> = match language {
        Language::Js(source_type) => {
            let (root, embedded_in) = js_root_of(request);
            let options = if matches!(
                root,
                JsRoot::Program {
                    layout: ProgramLayout::Bare,
                    ..
                }
            ) {
                settings.js.clone()
            } else {
                settings.js_fragment.clone()
            };
            oxc_formatter::format_to_ir(
                session,
                text,
                source_type,
                options,
                root,
                embedded_in,
                request.preformatted,
            )
        }
        Language::Css(variant) => css_ir(settings, session, request, variant),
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
                    });
            let in_html = || {
                request
                    .parent_context_as::<HtmlishEmbeddedIn>()
                    .map(|&c| HtmlishEmbeddedIn {
                        indent_multiple_roots: false,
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
    if settings.samples.load(Ordering::Relaxed) == 0 && is_broken_block(language, request, &ir) {
        settings.kept_code.store(true, Ordering::Relaxed);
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

fn is_broken_block(
    language: Language,
    request: &DispatchRequest<'_, '_>,
    ir: &Result<EmbeddedIr<'_>, EmbeddedError>,
) -> bool {
    match (language, ir) {
        (Language::Js(_), Err(EmbeddedError::Syntax(_))) => {
            request.parent_context_as::<JsInVueTemplate>().is_none()
        }
        (Language::Css(_), Err(_)) => {
            request
                .parent_context_as::<CssInHtmlStyleAttribute>()
                .is_none()
                && request.parent_context_as::<CssInJsTemplate>().is_none()
        }
        _ => false,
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
        JsEmbeddedIn::default(),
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
