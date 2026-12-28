/*! Passes that add or remove single tokens and the Objective-C header guess, ported from
`clang/lib/Format/Format.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use rustc_hash::{FxHashMap, FxHashSet};

use crate::analyzer::{Analyzer, Context};
use crate::annotator::TokenAnnotator;
use crate::kinds::{Kind, Kw, LangOpts, ObjC, TT};
use crate::line::Line;
use crate::macros::Names;
use crate::objc_header::{Outlook, outlook};
use crate::raw_lexer::RawLexer;
use crate::replacements::{Replacement, Replacements};
use crate::style::{EnumTrailingCommaStyle, FormatStyle};
use crate::token::{
    FormatToken, OptTok, Tok, follows_a_result_type, is_behind_parameters, names_a_macro,
};
use crate::verify::has_line_break;

const FOUNDATION_IDENTIFIERS: [&str; 75] = [
    "CGFloat",
    "CGPoint",
    "CGPointMake",
    "CGPointZero",
    "CGRect",
    "CGRectEdge",
    "CGRectInfinite",
    "CGRectMake",
    "CGRectNull",
    "CGRectZero",
    "CGSize",
    "CGSizeMake",
    "CGVector",
    "CGVectorMake",
    "FOUNDATION_EXPORT",
    "FOUNDATION_EXTERN",
    "NSAffineTransform",
    "NSArray",
    "NSAttributedString",
    "NSBlockOperation",
    "NSBundle",
    "NSCache",
    "NSCalendar",
    "NSCharacterSet",
    "NSCountedSet",
    "NSData",
    "NSDataDetector",
    "NSDecimal",
    "NSDecimalNumber",
    "NSDictionary",
    "NSEdgeInsets",
    "NSError",
    "NSErrorDomain",
    "NSHashTable",
    "NSIndexPath",
    "NSIndexSet",
    "NSInteger",
    "NSInvocationOperation",
    "NSLocale",
    "NSMapTable",
    "NSMutableArray",
    "NSMutableAttributedString",
    "NSMutableCharacterSet",
    "NSMutableData",
    "NSMutableDictionary",
    "NSMutableIndexSet",
    "NSMutableOrderedSet",
    "NSMutableSet",
    "NSMutableString",
    "NSNumber",
    "NSNumberFormatter",
    "NSObject",
    "NSOperation",
    "NSOperationQueue",
    "NSOperationQueuePriority",
    "NSOrderedSet",
    "NSPoint",
    "NSPointerArray",
    "NSQualityOfService",
    "NSRange",
    "NSRect",
    "NSRegularExpression",
    "NSSet",
    "NSSize",
    "NSString",
    "NSTimeZone",
    "NSUInteger",
    "NSURL",
    "NSURLComponents",
    "NSURLQueryItem",
    "NSUUID",
    "NSValue",
    "NS_ASSUME_NONNULL_BEGIN",
    "UIImage",
    "UIView",
];

pub fn is_foundation_identifier(text: &str) -> bool {
    text.starts_with(['C', 'F', 'N', 'U']) && FOUNDATION_IDENTIFIERS.binary_search(&text).is_ok()
}

fn replace_token(tok: Tok<'_>, next: Option<Tok<'_>>, result: &mut Replacements, text: &str) {
    let start = match next {
        Some(next) if next.newlines_before.get() == 0 && next.is_not(Kind::Eof) => {
            next.ws_start.set(tok.ws_start.get());
            next.ws_end.set(tok.ws_end.get());
            tok.loc.get()
        }
        _ => tok.ws_start.get(),
    };
    let _ = result.add(Replacement::range(start, tok.end_loc(), text));
}

fn unfinalized(line: Line<'_>) -> impl Iterator<Item = Tok<'_>> {
    std::iter::successors(Some(line.first), |tok| tok.nxt()).take_while(|tok| !tok.finalized.get())
}

#[derive(Default)]
pub struct ParensRemover;

impl Analyzer for ParensRemover {
    fn analyze<'a>(
        &mut self,
        _context: &Context<'a, '_>,
        _style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        let mut result = Replacements::default();
        remove_parens(lines, &mut result);
        (result, 0)
    }
}

fn remove_parens(lines: &[Line<'_>], result: &mut Replacements) {
    for line in lines {
        remove_parens(&line.children.borrow(), result);
        if !line.affected.get() {
            continue;
        }
        for tok in unfinalized(line) {
            if tok.optional.get() && tok.is((Kind::LParen, Kind::RParen)) {
                replace_token(tok, tok.nxt(), result, " ");
            }
        }
    }
}

#[derive(Default)]
pub struct BracesInserter;

impl Analyzer for BracesInserter {
    fn analyze<'a>(
        &mut self,
        _context: &Context<'a, '_>,
        _style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        let mut result = Replacements::default();
        insert_braces(lines, &mut result);
        (result, 0)
    }
}

fn insert_braces(lines: &[Line<'_>], result: &mut Replacements) {
    let mut opening_brace_surplus = 0_usize;
    for line in lines {
        insert_braces(&line.children.borrow(), result);
        if !line.affected.get() && opening_brace_surplus == 0 {
            continue;
        }
        for tok in unfinalized(line) {
            let brace_count = tok.brace_count.get();
            if brace_count == 0 {
                continue;
            }
            let brace = if brace_count < 0 {
                if !line.affected.get() {
                    break;
                }
                opening_brace_surplus += 1;
                if tok.is(Kind::Comment) { "\n{" } else { "{" }.to_owned()
            } else {
                if opening_brace_surplus == 0 {
                    break;
                }
                let brace_count =
                    usize::from(brace_count.unsigned_abs()).min(opening_brace_surplus);
                opening_brace_surplus -= brace_count;
                format!("\n{}", "}".repeat(brace_count))
            };
            tok.brace_count.set(0);
            let _ = result.add(Replacement::new(tok.end_loc(), 0, brace));
        }
    }
}

#[derive(Default)]
pub struct BracesRemover;

impl Analyzer for BracesRemover {
    fn analyze<'a>(
        &mut self,
        _context: &Context<'a, '_>,
        _style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        let mut result = Replacements::default();
        remove_braces(lines, &mut result);
        (result, 0)
    }
}

fn remove_braces(lines: &[Line<'_>], result: &mut Replacements) {
    for (index, line) in lines.iter().enumerate() {
        remove_braces(&line.children.borrow(), result);
        if !line.affected.get() {
            continue;
        }
        let next_line = lines.get(index + 1);
        for tok in unfinalized(line) {
            if !tok.optional.get() || tok.is_none_of((Kind::LBrace, Kind::RBrace)) {
                continue;
            }
            if tok.matching().is_some_and(|other| other.finalized.get()) {
                continue;
            }
            let next = tok.nxt().or_else(|| next_line.map(|line| line.first));
            let text = if tok.is(Kind::LBrace) { " " } else { "" };
            replace_token(tok, next, result, text);
        }
    }
}

pub struct SemiRemover<'n> {
    pub names: &'n Names<'n>,
}

impl Analyzer for SemiRemover<'_> {
    fn analyze<'a>(
        &mut self,
        _context: &Context<'a, '_>,
        style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        let mut result = Replacements::default();
        remove_semi(
            &TokenAnnotator::new(style),
            &self.names.defined,
            lines,
            &mut result,
        );
        (result, 0)
    }
}

fn first_code(line: Line<'_>) -> Option<Tok<'_>> {
    std::iter::successors(Some(line.first), |tok| tok.nxt()).find(|tok| tok.is_not(Kind::Comment))
}

fn remove_semi<'a>(
    annotator: &TokenAnnotator<'_>,
    defined: &FxHashSet<&str>,
    lines: &[Line<'a>],
    result: &mut Replacements,
) {
    let mut headers = FxHashMap::default();
    let mut header = None;
    for &line in lines {
        if line.first.is(TT::FunctionLBrace)
            && let Some(header) = header
        {
            headers.insert(line.first.loc.get(), header);
        }
        if first_code(line).is_some_and(|tok| tok.is_not(Kind::Hash)) {
            header = Some(line.last());
        }
    }
    let has_a_semicolon_to_remove = |tok: Tok<'a>| {
        let l_brace = tok
            .prev()
            .filter(|previous| previous.is(Kind::RBrace))
            .and_then(FormatToken::matching)
            .filter(|l_brace| l_brace.is(TT::FunctionLBrace));
        l_brace.is_some_and(|l_brace| {
            let header = headers.get(&l_brace.loc.get()).copied();
            !starts_with_a_macro(l_brace.prev().or(header), |name| defined.contains(name))
        })
    };
    for (index, &line) in lines.iter().enumerate() {
        remove_semi(annotator, defined, &line.children.borrow(), result);
        if !line.affected.get() {
            continue;
        }
        annotator.calculate_formatting_information(line);
        let next_line = lines.get(index + 1);
        for tok in unfinalized(line) {
            if tok.is_not(Kind::Semi) || (!tok.optional.get() && !has_a_semicolon_to_remove(tok)) {
                continue;
            }
            let next = tok.nxt().or_else(|| next_line.map(|line| line.first));
            replace_token(tok, next, result, "");
        }
    }
}

pub struct EnumTrailingCommaEditor<'n> {
    pub names: &'n Names<'n>,
}

impl Analyzer for EnumTrailingCommaEditor<'_> {
    fn analyze<'a>(
        &mut self,
        context: &Context<'a, '_>,
        style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        let mut result = Replacements::default();
        let code = context.env.code;
        edit_enum_trailing_comma(
            style.enum_trailing_comma,
            self.names,
            code,
            LangOpts::new(style),
            lines,
            &mut result,
        );
        (result, 0)
    }
}

fn names_a_base<'a>(header_backwards: impl Iterator<Item = Tok<'a>>) -> bool {
    let mut parentheses = 0_usize;
    let mut angles = 0_usize;
    let mut has_a_colon = false;
    for tok in header_backwards {
        if tok.is(Kind::RParen) {
            parentheses += 1;
        } else if tok.is(Kind::LParen) {
            parentheses = parentheses.saturating_sub(1);
        } else if tok.is(Kind::Greater) {
            angles += usize::from(parentheses == 0);
        } else if tok.is(Kind::Less) {
            angles = angles.saturating_sub(usize::from(parentheses == 0));
        } else if parentheses == 0 && angles == 0 {
            has_a_colon |= tok.is(Kind::Colon);
            if has_a_colon && tok.is((Kind::KwClass, Kind::KwStruct, Kind::KwUnion)) {
                return true;
            }
        }
    }
    false
}

pub fn starts_with_a_macro(
    before_the_brace: Option<Tok<'_>>,
    is_defined: impl Fn(&str) -> bool,
) -> bool {
    let header = || std::iter::successors(before_the_brace, |tok| tok.prev());
    if before_the_brace.is_some() && !header().any(|tok| tok.is(Kind::LParen)) {
        return true;
    }
    let first = header().filter(|tok| tok.is_not(Kind::Comment)).last();
    if first.is_some_and(|first| is_defined(first.text.get())) || names_a_base(header()) {
        return true;
    }
    let mut last = before_the_brace.and_then(|tok| {
        if tok.is(Kind::Comment) {
            tok.previous_non_comment()
        } else {
            Some(tok)
        }
    });
    last = parameters_before_a_colon(last).or(last);
    let mut is_named = false;
    while let Some(word) =
        last.filter(|tok| tok.is(Kind::Identifier) || is_behind_parameters(tok.text.get()))
    {
        is_named |= !is_behind_parameters(word.text.get()) && !names_a_macro(word.text.get());
        last = word.previous_non_comment();
    }
    let Some(name) = last.and_then(called_name) else {
        return false;
    };
    (names_a_macro(name.text.get()) || is_defined(name.text.get()))
        && (is_named
            || !follows_a_result_type(
                std::iter::successors(name.previous_non_comment(), |tok| {
                    tok.previous_non_comment()
                })
                .map(|tok| Some(tok.text.get()).filter(|code| !code.contains('"'))),
            ))
}

fn parameters_before_a_colon(last: Option<Tok<'_>>) -> Option<Tok<'_>> {
    let mut depth = 0_usize;
    for tok in std::iter::successors(last, |tok| tok.previous_non_comment()) {
        if tok.is((Kind::RParen, Kind::RSquare, Kind::RBrace)) {
            depth += 1;
        } else if tok.is((Kind::LParen, Kind::LSquare, Kind::LBrace)) {
            depth = depth.checked_sub(1)?;
        } else if depth == 0 && tok.is(Kind::Colon) {
            return std::iter::successors(tok.previous_non_comment(), |tok| {
                tok.previous_non_comment()
            })
            .find(|tok| !is_behind_parameters(tok.text.get()))
            .filter(|before| before.is(Kind::RParen));
        }
    }
    None
}

fn called_name(last: Tok<'_>) -> Option<Tok<'_>> {
    let mut depth = 0_usize;
    let mut at = Some(last);
    while let Some(tok) = at {
        if tok.is(Kind::RParen) {
            depth += 1;
        } else if tok.is(Kind::LParen) {
            depth = depth.saturating_sub(1);
        }
        if depth == 0 {
            break;
        }
        at = tok.prev();
    }
    at.filter(|open| open.is(Kind::LParen))
        .and_then(FormatToken::previous_non_comment)
        .filter(|name| name.is(Kind::Identifier))
}

fn ends_with_a_list_macro(last: Tok<'_>, names: &Names<'_>) -> bool {
    if names.ends_a_list(last.text.get()) {
        return true;
    }
    called_name(last).is_some_and(|name| {
        names.ends_a_list(name.text.get())
            || name
                .previous_non_comment()
                .is_none_or(|before| before.is((Kind::Comma, Kind::LBrace, Kind::RParen)))
    })
}

fn holds_code(gap: &str, lang: LangOpts) -> bool {
    let mut lexer = RawLexer::new(gap, lang);
    let mut in_directive = false;
    let mut end = 0;
    loop {
        let token = lexer.lex();
        if token.kind == Kind::Eof {
            return false;
        }
        let start = token.start as usize;
        in_directive &= !has_line_break(gap.get(end..start).unwrap_or_default());
        in_directive |= token.kind == Kind::Hash;
        if !in_directive && token.kind != Kind::Comment {
            return true;
        }
        end = start + token.len as usize;
    }
}

fn ends_with_other_code(gap: &str) -> bool {
    gap.lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let code = line
                .strip_prefix("/*")
                .and_then(|rest| rest.split_once("*/"));
            code.map_or(line, |(_, code)| code.trim_start())
                .strip_prefix('#')
        })
        .any(|directive| {
            let word = directive.trim_start();
            ["include", "import", "else", "elif"]
                .iter()
                .any(|name| word.starts_with(name))
        })
}

fn edit_enum_trailing_comma(
    style: EnumTrailingCommaStyle,
    names: &Names<'_>,
    code: &str,
    lang: LangOpts,
    lines: &[Line<'_>],
    result: &mut Replacements,
) {
    let mut in_enum_braces = false;
    let mut before_r_brace: Option<Tok<'_>> = None;
    for line in lines {
        if line.in_pp_directive.get() {
            continue;
        }
        edit_enum_trailing_comma(style, names, code, lang, &line.children.borrow(), result);
        for tok in unfinalized(line) {
            if tok.is_not(TT::EnumRBrace) {
                if tok.is(TT::EnumLBrace) {
                    in_enum_braces = true;
                } else if in_enum_braces && tok.is_not(Kind::Comment) {
                    before_r_brace = line.affected.get().then_some(tok);
                }
                continue;
            }
            in_enum_braces = false;
            let Some(before) =
                before_r_brace.filter(|before| !before.has_enum_trailing_comma_handled.get())
            else {
                continue;
            };
            let gap = before.end_loc() as usize..tok.loc.get() as usize;
            let gap = code.get(gap).unwrap_or_default();
            if ends_with_other_code(gap) || holds_code(gap, lang) {
                before_r_brace = None;
                continue;
            }
            if before.is(Kind::Comma) {
                if style == EnumTrailingCommaStyle::Remove {
                    replace_token(before, before.nxt(), result, "");
                }
            } else if style == EnumTrailingCommaStyle::Insert
                && !ends_with_a_list_macro(before, names)
            {
                let _ = result.add(Replacement::new(before.end_loc(), 0, ","));
            }
            before.has_enum_trailing_comma_handled.set(true);
            before_r_brace = None;
        }
    }
}

#[derive(Default)]
pub struct ObjCHeaderStyleGuesser {
    pub is_objc: bool,
}

impl Analyzer for ObjCHeaderStyleGuesser {
    fn outlook(&self, tokens: &[Tok<'_>]) -> Outlook {
        outlook(tokens)
    }

    fn analyze<'a>(
        &mut self,
        _context: &Context<'a, '_>,
        _style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        self.is_objc = guess_is_objc(lines);
        (Replacements::default(), 0)
    }
}

fn guess_is_objc(lines: &[Line<'_>]) -> bool {
    lines.iter().any(|line| {
        let first = line.first.text.get();
        if first.starts_with('#') || first == "__pragma" || first == "_Pragma" {
            return false;
        }
        std::iter::successors(Some(line.first), |tok| tok.nxt()).any(is_objc_token)
            || guess_is_objc(&line.children.borrow())
    })
}

fn is_objc_token(tok: Tok<'_>) -> bool {
    (tok.prev().is(Kind::At)
        && (tok.is_not(ObjC::None) || tok.is((Kind::NumericConstant, Kind::LSquare, Kind::LBrace))))
        || (tok.kind.get().is_any_identifier() && is_foundation_identifier(tok.text.get()))
        || tok.is(TT::ObjCStringLiteral)
        || tok.is((
            Kw::NsClosedEnum,
            Kw::NsEnum,
            Kw::NsErrorEnum,
            Kw::NsOptions,
            TT::ObjCBlockLBrace,
            TT::ObjCBlockLParen,
            TT::ObjCDecl,
            TT::ObjCForIn,
            TT::ObjCMethodExpr,
            TT::ObjCMethodSpecifier,
            TT::ObjCProperty,
            TT::ObjCSelector,
        ))
}

#[cfg(test)]
mod tests {
    use super::FOUNDATION_IDENTIFIERS;

    #[test]
    fn foundation_identifiers_are_sorted() {
        assert!(FOUNDATION_IDENTIFIERS.is_sorted());
    }
}
