use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::Arc;

use markup_fmt::{ExprKind, Expressions, FlatExpr, Place};
use oxc_allocator::{Allocator, ArenaVec};
use oxc_formatter::{
    ExpressionLayout, JsEmbeddedIn, JsFormatOptions, JsRoot, ProgramLayout, ProgramSemicolons,
    QuoteProperties, QuoteStyle, Semicolons, SourceType,
};
use oxc_formatter_core::{
    Document, EmbeddedIr, FormatElement, FormatOptions, FormatSession, IndentWidth, InputKind,
    Interned, LineEnding, LineMode, PrintMode, PrintWidth, SessionServices, Tag, text_width,
};

use super::super::depth::{Syntax, is_too_deep};
use super::super::options::Options;
use super::{Settings, dispatcher, expression};

const AFTER: &str = "}";

pub(in crate::fmt) struct SvelteExpressions<'o>(pub(in crate::fmt) &'o Options);

impl SvelteExpressions<'_> {
    fn format<T>(
        &self,
        code: &str,
        kind: ExprKind,
        print: impl for<'a> FnOnce(&'a Allocator, &[FormatElement<'a>], &JsFormatOptions) -> Option<T>,
    ) -> Option<T> {
        if is_too_deep(code, Syntax::Script { jsx: false }) {
            return None;
        }
        let mut settings = Settings::new(self.0, code);
        match kind {
            ExprKind::InAttribute => settings.js.quote_style = QuoteStyle::Single,
            ExprKind::Pattern => {
                settings.js.quote_properties = QuoteProperties::Preserve;
                if code.contains('\'') {
                    settings.js.quote_style = QuoteStyle::Single;
                }
            }
            ExprKind::Declaration => settings.js.semicolons = Semicolons::AsNeeded,
            _ => {}
        }
        let options = settings.js.clone();
        let services = SessionServices {
            embedded_languages_off: !settings.embedded,
            dispatcher: Some(dispatcher(Arc::new(settings))),
            string_embedder: None,
            tailwind_sorter: None,
        };
        let allocator = Allocator::default();
        let session = FormatSession::with_services(&allocator, InputKind::PhysicalFile, services);
        let root = match kind {
            ExprKind::Expression | ExprKind::InAttribute | ExprKind::SingleLine => {
                JsRoot::Expression(expression(ExpressionLayout::Statement))
            }
            ExprKind::Binding => JsRoot::Expression(expression(ExpressionLayout::OwnLines)),
            ExprKind::Declarator => JsRoot::Expression(expression(ExpressionLayout::Bare)),
            ExprKind::Pattern => JsRoot::FunctionParams {
                parens_when_many: false,
            },
            ExprKind::Declaration | ExprKind::Signature => JsRoot::Program {
                semicolons: ProgramSemicolons::AsOptions,
                layout: ProgramLayout::Bare,
            },
        };
        let function;
        let code = if kind == ExprKind::Signature {
            function = format!("function {code} {{}}");
            &function
        } else {
            code
        };
        let EmbeddedIr { ir } = oxc_formatter::format_to_ir(
            &session,
            code,
            SourceType::ts(),
            options.clone(),
            root,
            JsEmbeddedIn::default(),
            None,
        )
        .ok()?;
        match kind {
            ExprKind::SingleLine | ExprKind::Pattern => {
                print(&allocator, &without_lines(&ir, &allocator), &options)
            }
            ExprKind::Signature => print(&allocator, signature(&ir)?, &options),
            _ => print(&allocator, &ir, &options),
        }
    }

    fn print(
        &self,
        allocator: &Allocator,
        elements: &[FormatElement<'_>],
        options: &JsFormatOptions,
        place: Option<Place>,
    ) -> Option<String> {
        let (levels, column, trailing) = place.map_or((0, 0, 1), |place| {
            (place.levels, place.column, place.trailing)
        });
        let after = AFTER.repeat(trailing);
        let width = if place.is_some() {
            u32::from(self.0.print_width_or(80))
        } else {
            u32::MAX
        };
        let mut all = ArenaVec::new_in(&allocator);
        all.extend((0..levels).map(|_| FormatElement::Tag(Tag::StartIndent)));
        all.extend(elements.iter().cloned());
        all.push(FormatElement::text(&after, options.indent_width()));
        all.extend((0..levels).map(|_| FormatElement::Tag(Tag::EndIndent)));
        let options = options
            .as_print_options()
            .with_line_ending(LineEnding::Lf)
            .with_print_width(PrintWidth::new(width))
            .with_start_column(u32::try_from(column).ok()?);
        let printed = Document::new(all, Vec::new()).print(0, options).ok()?;
        printed.into_code().strip_suffix(&after).map(str::to_owned)
    }

    fn ends_in_comment(&self, text: &str) -> bool {
        text.ends_with("*/")
            || text.contains("//")
                && self
                    .format(&format!("[{text}]"), ExprKind::Expression, |_, _, _| {
                        Some(())
                    })
                    .is_none()
    }

    fn width_to_line(
        elements: &[FormatElement<'_>],
        indent_width: IndentWidth,
        width: &mut u32,
        skipped: &mut usize,
    ) -> ControlFlow<()> {
        for element in elements {
            if skip(element, PrintMode::Expanded, skipped) {
                continue;
            }
            let text = match element {
                FormatElement::Space => " ",
                FormatElement::Token { text } | FormatElement::Text { text, .. } => text.as_str(),
                FormatElement::Line(_) => return ControlFlow::Break(()),
                FormatElement::Interned(inner) => {
                    Self::width_to_line(inner, indent_width, width, skipped)?;
                    continue;
                }
                FormatElement::BestFitting(best) => {
                    Self::width_to_line(best.most_expanded(), indent_width, width, skipped)?;
                    continue;
                }
                _ => continue,
            };
            let line = text.split('\n').next().unwrap_or_default();
            *width += text_width(line, indent_width);
            if line.len() < text.len() {
                return ControlFlow::Break(());
            }
        }
        ControlFlow::Continue(())
    }
}

impl Expressions for SvelteExpressions<'_> {
    fn flat(&self, code: &str, kind: ExprKind) -> Option<FlatExpr> {
        self.format(code, kind, |allocator, ir, options| {
            let mut before_line = 0;
            let breaks = Self::width_to_line(ir, options.indent_width(), &mut before_line, &mut 0)
                .is_break();
            let text = self.print(allocator, ir, options, None)?;
            if self.ends_in_comment(&text) {
                return None;
            }
            Some(FlatExpr {
                text,
                width_to_first_line: breaks
                    .then(|| usize::try_from(before_line).unwrap_or(usize::MAX)),
            })
        })
    }

    fn placed(&self, code: &str, kind: ExprKind, place: Place) -> Option<String> {
        self.format(code, kind, |allocator, ir, options| {
            self.print(allocator, ir, options, Some(place))
        })
    }
}

fn is_token(element: &FormatElement<'_>, token: &str) -> bool {
    matches!(element, FormatElement::Token { text } if text.as_str() == token)
}

fn signature<'i, 'a>(function: &'i [FormatElement<'a>]) -> Option<&'i [FormatElement<'a>]> {
    let [
        FormatElement::Token { .. },
        FormatElement::Space,
        signature @ ..,
        body,
        end,
    ] = function
    else {
        return None;
    };
    if !is_token(body, "{") || !is_token(end, "}") {
        return None;
    }
    let spaces = signature
        .iter()
        .rev()
        .take_while(|element| matches!(element, FormatElement::Space))
        .count();
    signature.get(..signature.len() - spaces)
}

fn skip(element: &FormatElement<'_>, printed: PrintMode, skipped: &mut usize) -> bool {
    match element {
        FormatElement::Tag(Tag::StartConditionalContent(condition)) => {
            let mode = if condition.group_id().is_some() {
                PrintMode::Flat
            } else {
                printed
            };
            if *skipped > 0 || condition.mode() != mode {
                *skipped += 1;
            }
            true
        }
        FormatElement::Tag(Tag::EndConditionalContent) => {
            *skipped = skipped.saturating_sub(1);
            true
        }
        _ => *skipped > 0,
    }
}

fn space_arguments(call: &mut ArenaVec<'_, FormatElement<'_>>) {
    let is_text = |element: &&FormatElement<'_>| !matches!(element, FormatElement::Tag(_));
    while let Some(at) = call.iter().position(|element| is_text(&element))
        && let Some(FormatElement::Interned(inner)) = call.get(at)
    {
        let inner = inner.clone();
        drop(call.splice(at..=at, inner.iter().cloned()));
    }
    if call
        .iter()
        .find(is_text)
        .is_some_and(|first| is_token(first, "("))
        && call
            .iter()
            .rfind(is_text)
            .is_some_and(|last| is_token(last, ")"))
        && let Some(open) = call.iter().position(|element| is_token(element, "("))
        && let Some(close) = call.iter().rposition(|element| is_token(element, ")"))
    {
        call.insert(close, FormatElement::Space);
        call.insert(open + 1, FormatElement::Space);
    }
}

fn without_lines<'a>(
    elements: &[FormatElement<'a>],
    allocator: &'a Allocator,
) -> ArenaVec<'a, FormatElement<'a>> {
    let mut out = ArenaVec::with_capacity_in(elements.len(), &allocator);
    push_without_lines(elements, allocator, &mut 0, &mut HashMap::new(), &mut out);
    out
}

type Converted<'a> = HashMap<*const FormatElement<'a>, Interned<'a>>;

fn push_without_lines<'a>(
    elements: &[FormatElement<'a>],
    allocator: &'a Allocator,
    skipped: &mut usize,
    converted: &mut Converted<'a>,
    out: &mut ArenaVec<'a, FormatElement<'a>>,
) {
    for element in elements {
        if skip(element, PrintMode::Flat, skipped) {
            continue;
        }
        match element {
            FormatElement::Line(LineMode::Soft) => {}
            FormatElement::Line(LineMode::SoftOrSpace) => out.push(FormatElement::Space),
            FormatElement::Interned(inner) => {
                if !converted.contains_key(&inner.as_ptr()) {
                    let mut own = ArenaVec::with_capacity_in(inner.len(), &allocator);
                    push_without_lines(inner, allocator, skipped, converted, &mut own);
                    let own = Interned::new(own);
                    if *skipped > 0 {
                        out.push(FormatElement::Interned(own));
                        continue;
                    }
                    _ = converted.insert(inner.as_ptr(), own);
                }
                out.extend(
                    converted
                        .get(&inner.as_ptr())
                        .cloned()
                        .map(FormatElement::Interned),
                );
            }
            FormatElement::BestFitting(best) => {
                let last = best.most_expanded();
                out.push(FormatElement::BestFitting(best.map_variants(
                    allocator,
                    |variant| {
                        let mut elements = ArenaVec::with_capacity_in(variant.len(), &allocator);
                        push_without_lines(variant, allocator, &mut 0, converted, &mut elements);
                        if std::ptr::eq(variant, last) {
                            space_arguments(&mut elements);
                        }
                        elements.into_arena_slice()
                    },
                )));
            }
            element => out.push(element.clone()),
        }
    }
}
