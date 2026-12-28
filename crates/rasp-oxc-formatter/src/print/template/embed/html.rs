use oxc_allocator::ArenaStringBuilder;
use oxc_ast::ast::*;
use oxc_formatter_core::{
    FormatElement, Placeholder, PlaceholderPiece, dispatch_fragment_ir, map_text_in_ir,
};

use crate::{
    ast_nodes::{AstNode, AstNodes},
    embed_context::{HTML_PLACEHOLDER_PREFIX, HTML_PLACEHOLDER_SUFFIX, HtmlInJsTemplate},
    format_args,
    formatter::prelude::*,
    print::template::{
        FormatTemplateExpression, FormatTemplateExpressionOptions, TemplateExpression,
    },
    write,
};

/// Format an HTML(Angular)-in-JS template literal via the dispatcher with placeholder replacement.
///
/// Uses `.cooked` values (unlike CSS which uses `.raw`), joins quasis with
/// `oxfmt_html_{depth}_{N}_` placeholders ([`HTML_PLACEHOLDER_PREFIX`]), formats via the given `embedded_language`,
/// then replaces placeholder occurrences in the resulting IR with `${expr}` IR.
///
/// Supports both html-in-js and angular-in-js (`@Component({ template })`).
pub(super) fn format_html_doc<'a>(
    quasi: &AstNode<'_, 'a, TemplateLiteral<'a>>,
    f: &mut JsFormatter<'_, 'a>,
    is_angular: bool,
) -> bool {
    let embedded_language = if is_angular { "angular-html" } else { "html" };
    let quasis = &quasi.quasis;
    let expressions: Vec<_> = quasi.expressions().iter().collect();

    // Phase 0: No expressions
    if expressions.is_empty() {
        let Some(cooked) = super::printable_cooked_text(&quasis[0]) else { return false };

        if cooked.trim().is_empty() {
            write!(f, ["``"]);
            return true;
        }

        let has_leading_ws = cooked.starts_with(|c: char| c.is_ascii_whitespace());
        let has_trailing_ws = cooked.ends_with(|c: char| c.is_ascii_whitespace());
        let ws_ignore = f.options().html_whitespace_sensitivity_ignore;

        if has_trailing_ws && ends_in_kept_text(cooked) {
            return false;
        }

        let context = html_in_js_template(quasi, has_leading_ws, has_trailing_ws, ws_ignore);
        let Some(ir) = dispatch_fragment_ir(f, embedded_language, cooked, Some(&context)) else {
            return false;
        };

        // Re-escape template chars in `Text` runs:
        // the IR is reinserted into a JS template literal built from `.cooked` values.
        let ir = super::escape_text_in_ir(ir, f, super::escape_template_chars);

        let content = format_once(|f| f.write_elements(ir));
        write_html_template(f, &content, has_leading_ws, has_trailing_ws, ws_ignore);
        return true;
    }

    // Phase 1: Build joined text using .cooked with HTML placeholders
    // quasis[0].cooked + "oxfmt_html_{depth}_0_" + quasis[1].cooked + ...
    let allocator = f.allocator();
    let prefix = std::format!("{HTML_PLACEHOLDER_PREFIX}{}_", f.session().dispatch_depth());
    let placeholder = Placeholder { prefix: &prefix, suffix: HTML_PLACEHOLDER_SUFFIX };
    let joined = {
        let mut sb = ArenaStringBuilder::new_in(allocator);
        for (idx, quasi_elem) in quasis.iter().enumerate() {
            if idx > 0 {
                placeholder.write(&mut sb, idx - 1);
            }
            let Some(cooked) = super::printable_cooked_text(quasi_elem) else { return false };
            sb.push_str(cooked);
        }
        sb.into_str()
    };

    let has_leading_ws = joined.starts_with(|c: char| c.is_ascii_whitespace());
    let has_trailing_ws = joined.ends_with(|c: char| c.is_ascii_whitespace());
    let ws_ignore = f.options().html_whitespace_sensitivity_ignore;

    if has_trailing_ws && ends_in_kept_text(joined) {
        return false;
    }

    // Phase 2: Format via the dispatcher (IR path)
    let context = html_in_js_template(quasi, has_leading_ws, has_trailing_ws, ws_ignore);
    let Some(ir) = dispatch_fragment_ir(f, embedded_language, joined, Some(&context)) else {
        return false;
    };

    // Validate before formatting any expression.
    // Formatting consumes comment state,
    // so discovering an unusable placeholder layout afterwards would make the verbatim fallback unsafe.
    if !placeholder.are_sequential(&ir, expressions.len()) {
        return false;
    }

    // Format every expression exactly once.
    // These elements are cloned into all `BestFitting` variants.
    // Each is host IR spliced into the child's (`host_part`)
    let mut formatted_expressions = Vec::with_capacity(expressions.len());
    for expr in expressions {
        let te = TemplateExpression::Expression(expr);
        let element = f
            .intern(&host_part(&FormatTemplateExpression::new(
                &te,
                FormatTemplateExpressionOptions::default(),
            )))
            .expect("a template expression always emits non-empty IR");
        formatted_expressions.push(element);
    }

    // Phase 3: Rebuild the IR in one pass, re-escaping template chars in `Text` runs
    // (the IR is reinserted into a JS template literal built from `.cooked` values)
    // and substituting placeholders inside every `BestFitting` variant.
    // Escaping cannot alter placeholders: the sentinel is ASCII word characters only.
    // A run ending with a placeholder ends with the sentinel, so only its last text piece meets the next run.
    let ir = map_text_in_ir(ir, allocator, &mut |text, next, out| {
        let escaped = super::escape_template_chars(text, next, allocator);
        let text = escaped.unwrap_or(text);
        if placeholder.pieces(text).any(|piece| matches!(piece, PlaceholderPiece::Index(_))) {
            for piece in placeholder.pieces(text) {
                match piece {
                    PlaceholderPiece::Text(text) => {
                        if !text.is_empty() {
                            out.push(FormatElement::text(text));
                        }
                    }
                    PlaceholderPiece::Index(index) => {
                        out.push(formatted_expressions[index].clone());
                    }
                }
            }
            return true;
        }
        // No placeholder to substitute; push the escaped text if escaping changed it
        let Some(text) = escaped else { return false };
        out.push(FormatElement::text(text));
        true
    });
    let format_content = format_once(move |f: &mut JsFormatter<'_, 'a>| f.write_elements(ir));
    write_html_template(
        f,
        &host_frame(&format_content),
        has_leading_ws,
        has_trailing_ws,
        ws_ignore,
    );
    true
}

fn ends_in_kept_text(html: &str) -> bool {
    ["pre", "listing", "textarea", "plaintext"].iter().any(|name| {
        let last = |mark: &str| {
            html.match_indices(mark)
                .filter(|(at, _)| {
                    html[at + mark.len()..]
                        .get(..name.len())
                        .is_some_and(|tag| tag.eq_ignore_ascii_case(name))
                })
                .map(|(at, _)| at)
                .last()
        };
        last("<") > last("</")
    })
}

/// The child indents its content only where the backticks hug it (the last case of [`write_html_template`]).
fn html_in_js_template(
    template: &AstNode<'_, '_, TemplateLiteral<'_>>,
    has_leading_ws: bool,
    has_trailing_ws: bool,
    ws_ignore: bool,
) -> HtmlInJsTemplate {
    HtmlInJsTemplate {
        indent_multiple_roots: !(ws_ignore || has_leading_ws && has_trailing_ws),
        names_ignore_case: !imports_htm(template),
    }
}

/// Whether the file loads `htm`, whose templates make properties of React or Preact, where `autoFocus` is not `autofocus`.
fn imports_htm(template: &AstNode<'_, '_, TemplateLiteral<'_>>) -> bool {
    template.ancestors().any(|ancestor| {
        let AstNodes::Program(program) = ancestor else { return false };
        program.body.iter().any(|statement| match statement {
            Statement::ImportDeclaration(import) => is_htm(&import.source),
            Statement::VariableDeclaration(declaration) => {
                let mut values = declaration.declarations.iter().filter_map(|it| it.init.as_ref());
                values.any(loads_htm)
            }
            _ => false,
        })
    })
}

fn loads_htm(value: &Expression<'_>) -> bool {
    match value.get_inner_expression() {
        Expression::CallExpression(call) => {
            if call.callee.is_specific_id("require") {
                let name = call.arguments.first();
                return matches!(name, Some(Argument::StringLiteral(name)) if is_htm(name));
            }
            loads_htm(&call.callee)
        }
        Expression::StaticMemberExpression(member) => loads_htm(&member.object),
        Expression::AwaitExpression(awaited) => loads_htm(&awaited.argument),
        Expression::ImportExpression(import) => {
            matches!(&import.source, Expression::StringLiteral(name) if is_htm(name))
        }
        _ => false,
    }
}

fn is_htm(name: &StringLiteral<'_>) -> bool {
    let name = name.value.as_str();
    name.is_some_and(|name| name.split(['/', '@', '?']).any(|part| part == "htm"))
}

// ---

/// Write the HTML template with appropriate wrapping based on whitespace and top-level count.
///
/// Prettier's wrapping logic:
/// - `htmlWhitespaceSensitivity: "ignore"`:
///   Always `group(["`", indent([hardline, group(content)]), hardline, "`"])`
/// - `htmlWhitespaceSensitivity: "css"` (default) or `"strict"`:
///   - Both leading+trailing whitespace: `group(["`", indent([line, group(content)]), line, "`"])`
///     → `line` becomes a space in flat mode, newline when expanded
///   - Otherwise: `group(["`", leadingWS?, maybeIndent(group(content)), trailingWS?, "`"])`
///     → content hugs the backtick directly
///     → multiple root elements wraps with `indent`, single does not
///     → the child does the `indent` on request ([`HtmlInJsTemplate`])
fn write_html_template<'a>(
    f: &mut JsFormatter<'_, 'a>,
    content: &impl Format<'a, JsFormatContext<'a>>,
    has_leading_ws: bool,
    has_trailing_ws: bool,
    ws_ignore: bool,
) {
    if ws_ignore {
        // group(["`", indent([hardline, group(content)]), hardline, "`"])
        write!(
            f,
            [group(&format_args!(
                "`",
                indent(&format_args!(hard_line_break(), group(content))),
                hard_line_break(),
                "`"
            ))]
        );
    } else if has_leading_ws && has_trailing_ws {
        // group(["`", indent([line, group(content)]), line, "`"])
        // `soft_line_break_or_space` = Prettier's `line`: space in flat mode, newline when expanded
        write!(
            f,
            [group(&format_args!(
                "`",
                indent(&format_args!(soft_line_break_or_space(), group(content))),
                soft_line_break_or_space(),
                "`"
            ))]
        );
    } else {
        // group(["`", leadingWS?, maybeIndent(group(content)), trailingWS?, "`"])
        let leading = if has_leading_ws { " " } else { "" };
        let trailing = if has_trailing_ws { " " } else { "" };
        write!(f, [group(&format_args!("`", leading, group(content), trailing, "`"))]);
    }
}
