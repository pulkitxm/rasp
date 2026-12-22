/*! Recognition of function declaration names, ported from
`clang/lib/Format/TokenAnnotator.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::annotating_parser::is_cpp_attribute;
use crate::kinds::{Kind, LangOpts, TT};
use crate::line::Line;
use crate::token::{OptTok, Tok};

fn skip_operator_name<'a>(lang: &LangOpts, start: Option<Tok<'a>>) -> Option<Tok<'a>> {
    let mut cursor = start;
    while let Some(mut next) = cursor {
        if next.is(TT::OverloadedOperatorLParen) {
            return Some(next);
        }
        if next.is(TT::OverloadedOperator) {
            cursor = next.nxt();
            continue;
        }
        if next.is_placement_operator() || next.is(Kind::KwCoAwait) {
            if let Some(after) = next.nxt()
                && after.starts_sequence((Kind::LSquare, Kind::RSquare))
            {
                next = after.nxt()?;
            }
        } else if next.starts_sequence((Kind::LSquare, Kind::RSquare)) {
            next = next.nxt()?;
        } else if (next.is_type_name(lang) || next.is(Kind::Identifier))
            && let Some(after) = next.nxt()
            && after.is_pointer_or_reference()
        {
            next = after;
        } else if next.is(TT::TemplateOpener)
            && let Some(closer) = next.matching()
        {
            next = closer;
        } else {
            break;
        }
        cursor = next.nxt();
    }
    None
}

fn find_parameter_list<'a>(
    lang: &LangOpts,
    current: Tok<'a>,
    is_cpp: bool,
) -> Option<Option<Tok<'a>>> {
    let mut cursor = current.nxt();
    while let Some(next) = cursor
        && next.starts_sequence((Kind::Hashhash, Kind::Identifier))
    {
        cursor = next.nxt().and_then(|after| after.nxt());
    }
    while let Some(next) = cursor {
        if next.is(TT::TemplateOpener)
            && let Some(closer) = next.matching()
        {
            cursor = closer.nxt();
        } else if next.is(Kind::Coloncolon) {
            let after = next.nxt()?;
            if after.is(Kind::KwOperator) {
                return Some(skip_operator_name(lang, after.nxt()));
            }
            if after.is_not(Kind::Identifier) {
                return None;
            }
            cursor = after.nxt();
        } else if is_cpp_attribute(is_cpp, next) {
            cursor = next.matching()?.nxt();
        } else if next.is(Kind::LParen) {
            break;
        } else {
            return None;
        }
    }
    Some(cursor)
}

pub(super) fn is_function_declaration_name<'a>(
    lang: &LangOpts,
    current: Tok<'a>,
    line: Line<'a>,
    closing_paren: &mut Option<Tok<'a>>,
) -> bool {
    if current.is(TT::FunctionDeclarationName) {
        return true;
    }
    if current.is_none_of((Kind::Identifier, Kind::KwOperator)) {
        return false;
    }
    let Some(previous) = current.previous_non_comment() else {
        return false;
    };
    if previous.previous_non_comment().is(TT::ObjCDecl) {
        return false;
    }

    let is_cpp = lang.cxx_operator_names || lang.c11;
    let next = if current.is(Kind::KwOperator) {
        if line.starts_with((Kind::KwFriend,)) {
            return true;
        }
        if previous.has_ident.get() && previous.is_none_of((Kind::KwReturn, Kind::KwCoReturn)) {
            return true;
        }
        if previous.is(Kind::RParen) && previous.is(TT::TypeDeclarationParen) {
            return true;
        }
        if !previous.is_pointer_or_reference() && previous.is_not(TT::TemplateCloser) {
            return false;
        }
        skip_operator_name(lang, current.nxt())
    } else {
        if current.is_not(TT::StartOfName) || current.nesting_level.get() != 0 {
            return false;
        }
        match find_parameter_list(lang, current, is_cpp) {
            Some(next) => next,
            None => return false,
        }
    };

    let Some(next) = next.filter(|next| next.is(Kind::LParen)) else {
        return false;
    };
    let Some(closing) = next.matching() else {
        return false;
    };
    *closing_paren = Some(closing);
    if line.last().is(Kind::LBrace) {
        return true;
    }
    if next.nxt().is_tok(closing) {
        return true;
    }
    if closing.nxt().is(TT::PointerOrReference) {
        return true;
    }
    if is_cpp && next.nxt().is(Kind::Identifier) && !line.ends_with((Kind::Semi,)) {
        return true;
    }

    let mut cursor = next.nxt();
    while let Some(tok) = cursor
        && !tok.same(closing)
    {
        if tok.is(TT::TypeDeclarationParen) {
            return true;
        }
        if tok.is_one_of((Kind::LParen, TT::TemplateOpener))
            && let Some(matching) = tok.matching()
        {
            cursor = matching.nxt();
            continue;
        }
        if tok.is(Kind::KwConst)
            || tok.is_type_name(lang)
            || tok.is_one_of((TT::PointerOrReference, TT::StartOfName, Kind::Ellipsis))
        {
            return true;
        }
        if tok.is_one_of((Kind::LBrace, TT::ObjCMethodExpr)) || tok.kind.get().is_literal() {
            return false;
        }
        cursor = tok.nxt();
    }
    false
}

pub(super) fn find_return_type_start<'a>(line: Line<'a>) -> Option<Tok<'a>> {
    let mut start = Some(line.first_non_comment()?);

    if start.is(Kind::KwTemplate) {
        let mut opener = start.and_then(|tok| tok.nxt());
        while let Some(tok) = opener
            && tok.is_not(TT::TemplateOpener)
        {
            opener = tok.nxt();
        }
        start = opener?.matching()?.nxt();
    }

    if start.is(TT::RequiresClause) {
        while let Some(tok) = start
            && !tok.closes_requires_clause.get()
        {
            start = tok.nxt();
        }
        start = start.and_then(|tok| tok.nxt());
    }

    while let Some(tok) = start {
        if tok.is_return_type_prefix_specifier()
            || tok.is_one_of((Kind::KwUuAttribute, Kind::KwUuDeclspec, TT::AttributeMacro))
        {
            let next = tok.nxt();
            start = if next.is(Kind::LParen)
                && let Some(closer) = next.and_then(|next| next.matching())
            {
                closer.nxt()
            } else {
                next
            };
            continue;
        }
        if tok.is(TT::AttributeLSquare)
            && let Some(closer) = tok.matching()
        {
            start = closer.nxt();
            continue;
        }
        break;
    }
    start
}
