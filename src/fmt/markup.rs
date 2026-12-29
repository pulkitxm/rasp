use anyhow::{Result, anyhow};
use oxc_allocator::Allocator;
use rasp_svelte_fmt::{Section, Sensitivity, SvelteOptions, format_svelte as format};

use super::options::{EndOfLine, Options, WhitespaceSensitivity};
use super::sort_order::SveltePart;
#[cfg(feature = "js")]
use crate::skipped::{PARTLY_PARSED, POSTCSS_ONLY};

pub(super) fn format_svelte(
    text: &str,
    options: &Options,
    keeps_code: &dyn Fn(&'static str),
) -> Result<String> {
    let svelte = SvelteOptions {
        print_width: options.print_width_or(80),
        indent_width: options.tab_width_or(2),
        use_tabs: options.tabs(),
        crlf: matches!(options.line_ending_for(text), EndOfLine::Crlf),
        bracket_same_line: options.bracket_same_line.unwrap_or(false),
        single_attribute_per_line: options.single_attribute_per_line.unwrap_or(false),
        allow_shorthand: options.svelte_allow_shorthand.unwrap_or(true),
        indent_script_and_style: options.svelte_indent_script_and_style.unwrap_or(true),
        whitespace_sensitivity: match options.html_whitespace_sensitivity {
            Some(WhitespaceSensitivity::Strict) => Sensitivity::Strict,
            Some(WhitespaceSensitivity::Ignore) => Sensitivity::Ignore,
            _ => Sensitivity::Css,
        },
        sections: options
            .svelte_sort_order
            .unwrap_or_default()
            .parts()
            .map(|part| match part {
                SveltePart::Options => Section::Options,
                SveltePart::Scripts => Section::Scripts,
                SveltePart::Markup => Section::Markup,
                SveltePart::Styles => Section::Styles,
            })
            .collect(),
    };
    let allocator = Allocator::default();
    #[cfg(feature = "js")]
    let result = {
        let embedder = embed::Embedder::new(options, text, &allocator);
        let formatted = format(
            &allocator,
            text,
            &svelte,
            &|code, text| {
                let is_data = matches!(code, rasp_svelte_fmt::Code::Json)
                    && (text.trim().is_empty() || super::block::is_expression(text));
                let formatted = embedder.format(code, text);
                if formatted.is_none() && !is_data {
                    keeps_code(match code {
                        rasp_svelte_fmt::Code::Style("pcss" | "postcss") => POSTCSS_ONLY,
                        _ => PARTLY_PARSED,
                    });
                }
                formatted
            },
            &embed::always_plain,
        );
        embedder.refuse_lost_sign(text)?;
        embedder.into_refusal(text)?;
        formatted
    };
    #[cfg(not(feature = "js"))]
    let _ = keeps_code;
    #[cfg(not(feature = "js"))]
    let result = format(&allocator, text, &svelte, &|_, _| None, &|_| false);
    result.map_err(|error| anyhow!("{error}"))
}

#[cfg(feature = "js")]
pub(super) mod embed {
    use std::sync::Arc;

    use anyhow::Result;
    use oxc_allocator::Allocator;
    use oxc_ast::ast::{Expression, UnaryOperator};
    use oxc_ast::ast::{JSXElement, JSXFragment};
    use oxc_ast_visit::Visit;
    use oxc_formatter::{
        ExpressionLayout, JsEmbeddedIn, JsRoot, ProgramLayout, ProgramSemicolons, QuoteStyle,
        SourceType,
    };
    use oxc_formatter_core::{FormatElement, FormatSession};
    use oxc_formatter_css::CssVariant;
    use oxc_formatter_json::JsonVariant;
    use rasp_svelte_fmt::Code;

    use crate::fmt::options::Options;
    use crate::fmt::oxc::{self, Refused, Settings};

    pub(super) fn always_plain(code: &str) -> bool {
        let allocator = Allocator::default();
        oxc_parser::Parser::new(&allocator, code, SourceType::ts())
            .parse_expression()
            .is_ok_and(|expression| is_always_plain(&expression))
    }

    #[derive(Default)]
    struct Markup {
        found: bool,
    }

    impl<'a> Visit<'a> for Markup {
        fn visit_jsx_element(&mut self, _: &JSXElement<'a>) {
            self.found = true;
        }

        fn visit_jsx_fragment(&mut self, _: &JSXFragment<'a>) {
            self.found = true;
        }
    }

    fn holds_jsx(code: &str, typescript: bool) -> bool {
        if !code.contains('/') || !code.contains('<') || !code.contains('>') {
            return false;
        }
        let allocator = Allocator::default();
        let code = format!("({code}\n)");
        let parse = |kind: SourceType| {
            let parser = oxc_parser::Parser::new(&allocator, &code, kind.with_module(true));
            let parsed = parser.parse();
            parsed.diagnostics.is_empty().then_some(parsed.program)
        };
        if parse(SourceType::ts()).is_none() {
            return true;
        }
        if typescript {
            return false;
        }
        let Some(program) = parse(SourceType::jsx()) else {
            return true;
        };
        let mut markup = Markup::default();
        markup.visit_program(&program);
        markup.found
    }

    fn is_always_plain(expression: &Expression<'_>) -> bool {
        match expression.get_inner_expression() {
            Expression::BooleanLiteral(_)
            | Expression::NumericLiteral(_)
            | Expression::BigIntLiteral(_)
            | Expression::StringLiteral(_)
            | Expression::TemplateLiteral(_)
            | Expression::BinaryExpression(_)
            | Expression::PrivateInExpression(_)
            | Expression::UpdateExpression(_) => true,
            Expression::UnaryExpression(unary) => unary.operator != UnaryOperator::Void,
            Expression::Identifier(name) => matches!(name.name.as_str(), "NaN" | "Infinity"),
            Expression::ConditionalExpression(choice) => {
                is_always_plain(&choice.consequent) && is_always_plain(&choice.alternate)
            }
            Expression::LogicalExpression(logical) => {
                is_always_plain(&logical.left) && is_always_plain(&logical.right)
            }
            Expression::SequenceExpression(sequence) => {
                sequence.expressions.last().is_some_and(is_always_plain)
            }
            _ => false,
        }
    }

    pub(in crate::fmt) struct Embedder<'a> {
        settings: Arc<Settings>,
        refused: Refused,
        session: FormatSession<'a>,
    }

    impl<'a> Embedder<'a> {
        pub(in crate::fmt) fn new(options: &Options, text: &str, allocator: &'a Allocator) -> Self {
            let mut settings = Settings::new(options, text);
            settings.js.arrow_type_parameter_comma = true;
            let settings = Arc::new(settings);
            let refused = Refused::default();
            let session = oxc::session(&settings, &refused, allocator);
            Self {
                settings,
                refused,
                session,
            }
        }

        pub(in crate::fmt) fn into_refusal(self, text: &str) -> Result<()> {
            self.refused.into_result(text)
        }

        pub(in crate::fmt) fn refuse_lost_sign(&self, text: &str) -> Result<()> {
            self.settings.refuse_lost_sign(text)
        }

        pub(in crate::fmt) fn plain_script(
            &self,
            text: &'a str,
            module: bool,
        ) -> Option<Vec<FormatElement<'a>>> {
            let root = JsRoot::Program {
                semicolons: ProgramSemicolons::AsOptions,
                layout: ProgramLayout::Bare,
            };
            let kind = if module {
                SourceType::jsx().with_module(true)
            } else {
                SourceType::jsx().with_script(true)
            };
            self.js_as(kind, text, false, root)
        }

        pub(in crate::fmt) fn format(
            &self,
            code: Code<'_>,
            text: &'a str,
        ) -> Option<Vec<FormatElement<'a>>> {
            let program = JsRoot::Program {
                semicolons: ProgramSemicolons::AsOptions,
                layout: ProgramLayout::Bare,
            };
            let ir = match code {
                Code::Expression {
                    typescript,
                    single_quote,
                } => {
                    let root = JsRoot::Expression(oxc::expression(ExpressionLayout::Inline));
                    return self.js(text, typescript, single_quote, root);
                }
                Code::Script { typescript } => {
                    return self.js(text, typescript, false, program);
                }
                Code::Json => {
                    let options = self.settings.json_options(JsonVariant::Json);
                    oxc_formatter_json::format_to_ir(&self.session, text, options).ok()?
                }
                Code::Style(language) => {
                    let variant = match language {
                        "scss" => CssVariant::Scss,
                        "less" => CssVariant::Less,
                        _ => CssVariant::Css,
                    };
                    let options = self.settings.css_options(variant);
                    oxc_formatter_css::format_to_ir(&self.session, text, options, None)
                        .inspect_err(|error| self.settings.note_lost_sign(error, text))
                        .ok()?
                }
            };
            Some(ir.ir.iter().cloned().collect())
        }

        fn js(
            &self,
            text: &'a str,
            typescript: bool,
            single_quote: bool,
            root: JsRoot,
        ) -> Option<Vec<FormatElement<'a>>> {
            if matches!(root, JsRoot::Expression(_)) && holds_jsx(text, typescript) {
                return None;
            }
            let kinds = if typescript {
                [SourceType::ts(), SourceType::tsx()]
            } else {
                [SourceType::jsx(), SourceType::ts()]
            };
            kinds
                .into_iter()
                .find_map(|kind| self.js_as(kind, text, single_quote, root))
        }

        fn js_as(
            &self,
            kind: SourceType,
            text: &'a str,
            single_quote: bool,
            root: JsRoot,
        ) -> Option<Vec<FormatElement<'a>>> {
            let mut options = self.settings.js.clone();
            if single_quote {
                options.quote_style = QuoteStyle::Single;
            }
            let embedded_in = JsEmbeddedIn::default();
            let kind = if matches!(root, JsRoot::Expression(_)) {
                oxc::without_html_comments(kind, text)
            } else {
                kind
            };
            let ir = oxc_formatter::format_to_ir(
                &self.session,
                text,
                kind,
                options,
                root,
                embedded_in,
                None,
            )
            .inspect_err(|error| self.refused.note(error, text));
            Some(ir.ok()?.ir.iter().cloned().collect())
        }
    }
}
