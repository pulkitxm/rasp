/*! Left or right alignment of type qualifiers, ported from
`clang/lib/Format/QualifierAlignmentFixer.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::analyzer::{Analyzer, Context};
use crate::kinds::{Kind, Kw, LangOpts, TT};
use crate::line::Line;
use crate::macros::Names;
use crate::replacements::{Replacement, Replacements};
use crate::style::FormatStyle;
use crate::token::{FormatToken, OptTok, Tok};

#[derive(Debug, Clone, Default)]
pub struct QualifierPasses {
    pub left: Vec<Kind>,
    pub right: Vec<Kind>,
    pub configured: Vec<Kind>,
}

fn token_from_qualifier(qualifier: &str) -> Kind {
    match qualifier {
        "const" => Kind::KwConst,
        "volatile" => Kind::KwVolatile,
        "static" => Kind::KwStatic,
        "inline" => Kind::KwInline,
        "constexpr" => Kind::KwConstexpr,
        "restrict" => Kind::KwRestrict,
        "friend" => Kind::KwFriend,
        _ => Kind::Identifier,
    }
}

pub fn prepare_passes(order: &[String]) -> QualifierPasses {
    let mut passes = QualifierPasses::default();
    let mut is_left = true;
    for qualifier in order {
        if qualifier == "type" {
            is_left = false;
            continue;
        }
        let token = token_from_qualifier(qualifier);
        if token == Kind::Identifier {
            continue;
        }
        passes.configured.push(token);
        if is_left {
            passes.left.insert(0, token);
        } else {
            passes.right.push(token);
        }
    }
    passes
}

fn replace(fixes: &mut Replacements, start: u32, end: u32, text: String) {
    let _ = fixes.add(Replacement::range(start, end, text));
}

fn remove_token(fixes: &mut Replacements, first: Tok<'_>) {
    replace(
        fixes,
        first.start_of_non_whitespace(),
        first.end_loc(),
        String::new(),
    );
}

fn insert_qualifier_after(fixes: &mut Replacements, first: Tok<'_>, qualifier: &str) {
    replace(
        fixes,
        first.loc.get(),
        first.end_loc(),
        format!("{} {qualifier}", first.text.get()),
    );
}

fn insert_qualifier_before(fixes: &mut Replacements, first: Tok<'_>, qualifier: &str) {
    replace(
        fixes,
        first.start_of_non_whitespace(),
        first.end_loc(),
        format!(" {qualifier} {}", first.text.get()),
    );
}

const fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t'..=b'\r')
}

fn rotate_tokens(fixes: &mut Replacements, first: Tok<'_>, last: Tok<'_>, left: bool) {
    let (begin, end) = if left {
        (Some(first), Some(last))
    } else {
        (first.nxt(), last.nxt())
    };

    let mut text = String::new();
    if left {
        text.push_str(last.text.get());
        text.push(' ');
    }

    let mut tok = begin;
    while let Some(current) = tok
        && !end.is_tok(current)
    {
        if text.bytes().last().is_some_and(|byte| !is_space(byte))
            && current.is_not(Kind::Coloncolon)
        {
            text.push(' ');
        }
        text.push_str(current.text.get());
        tok = current.nxt();
    }

    if !left {
        if text.bytes().next().is_some_and(|byte| !is_space(byte)) {
            text.push(' ');
        }
        text.push_str(first.text.get());
    }

    replace(fixes, first.start_of_non_whitespace(), last.end_loc(), text);
}

fn is_configured_qualifier(tok: Option<Tok<'_>>, qualifiers: &[Kind]) -> bool {
    tok.is_some_and(|tok| qualifiers.contains(&tok.kind.get()))
}

fn is_qualifier(tok: Option<Tok<'_>>) -> bool {
    tok.is_some_and(|tok| {
        matches!(
            tok.kind.get(),
            Kind::KwConst
                | Kind::KwVolatile
                | Kind::KwStatic
                | Kind::KwInline
                | Kind::KwConstexpr
                | Kind::KwRestrict
                | Kind::KwFriend
                | Kind::KwUNonnull
                | Kind::KwUNullable
                | Kind::KwUNullUnspecified
                | Kind::KwUuPtr32
                | Kind::KwUuPtr64
                | Kind::KwUuFuncref
        )
    })
}

pub fn is_qualifier_or_type(tok: Option<Tok<'_>>, lang: &LangOpts) -> bool {
    tok.is_some_and(|current| {
        current.is_type_name(lang) || current.is(Kind::KwAuto) || is_qualifier(tok)
    })
}

pub fn is_configured_qualifier_or_type(
    tok: Option<Tok<'_>>,
    qualifiers: &[Kind],
    lang: &LangOpts,
) -> bool {
    tok.is_some_and(|current| {
        current.is_type_name(lang)
            || current.is(Kind::KwAuto)
            || is_configured_qualifier(tok, qualifiers)
    })
}

pub struct LeftRightQualifierAlignmentFixer<'q> {
    qualifier: Kind,
    configured: &'q [Kind],
    right_align: bool,
    lang: LangOpts,
    names: &'q Names<'q>,
}

fn may_cross(first: Tok<'_>, last: Tok<'_>, names: &Names<'_>) -> bool {
    let mut closer = None;
    let mut tok = Some(first);
    while let Some(current) = tok {
        if current.is(Kind::Comment)
            || closer.is_none() && names.is_unlike_a_type(current.text.get())
        {
            return false;
        }
        if closer.is_tok(current) {
            closer = None;
        } else if closer.is_none() && current.is(TT::TemplateOpener) {
            closer = current.matching();
        }
        if current.same(last) {
            break;
        }
        tok = current.nxt();
    }
    true
}

const fn qualifier_text(qualifier: Kind) -> &'static str {
    match qualifier {
        Kind::KwConst => "const",
        Kind::KwVolatile => "volatile",
        Kind::KwStatic => "static",
        Kind::KwInline => "inline",
        Kind::KwConstexpr => "constexpr",
        Kind::KwRestrict => "restrict",
        Kind::KwFriend => "friend",
        _ => "",
    }
}

fn is_a_name_without_a_type(qualifier: Tok<'_>, name: Tok<'_>) -> bool {
    let ends_the_name = (Kind::Equal, Kind::Semi, Kind::Comma, Kind::LSquare);
    let is_the_whole_name = name.is(Kind::Identifier)
        && name
            .next_non_comment()
            .is_some_and(|next| next.is(ends_the_name));
    if !is_the_whole_name {
        return false;
    }
    let is_a_specifier = (
        Kind::KwConst,
        Kind::KwVolatile,
        Kind::KwStatic,
        Kind::KwExtern,
        Kind::KwRegister,
    );
    let mut first = qualifier.previous_non_comment();
    while let Some(specifier) = first.filter(|tok| tok.is(is_a_specifier)) {
        first = specifier.previous_non_comment();
    }
    first.is_none_or(|open| {
        open.is(Kind::LParen)
            && open
                .previous_non_comment()
                .is_some_and(|word| word.is(Kind::KwFor))
    })
}

impl<'q> LeftRightQualifierAlignmentFixer<'q> {
    pub fn new(
        style: &FormatStyle,
        qualifier: Kind,
        configured: &'q [Kind],
        right_align: bool,
        names: &'q Names<'q>,
    ) -> Self {
        Self {
            qualifier,
            configured,
            right_align,
            lang: LangOpts::new(style),
            names,
        }
    }

    fn fix_qualifier_alignment(&self, lines: &[Line<'_>], fixes: &mut Replacements) {
        for line in lines {
            self.fix_qualifier_alignment(&line.children.borrow(), fixes);
            if !line.affected.get() || line.in_pp_directive.get() {
                continue;
            }
            let first = line.first;
            if first.finalized.get() {
                continue;
            }
            let last = line.last();
            let mut tok = Some(first);
            while let Some(current) = tok
                && !current.same(last)
                && current.nxt().is_some()
            {
                if current.must_break_before.get() && !current.same(first) {
                    break;
                }
                if current.is(Kind::Comment) {
                    tok = current.nxt();
                    continue;
                }
                let analyzed = if self.right_align {
                    self.analyze_right(fixes, current)
                } else {
                    self.analyze_left(fixes, current)
                };
                tok = analyzed.nxt();
            }
        }
    }

    fn rotate(&self, fixes: &mut Replacements, first: Tok<'_>, last: Tok<'_>, left: bool) {
        if may_cross(first, last, self.names) {
            rotate_tokens(fixes, first, last, left);
        }
    }

    fn analyze_right<'a>(&self, fixes: &mut Replacements, tok: Tok<'a>) -> Tok<'a> {
        if tok.is_not(self.qualifier) {
            return tok;
        }

        let mut next = tok.next_non_comment();
        if next.is_none() {
            return tok;
        }

        let mut previous_check = tok.previous_non_comment();
        while let Some(previous) = previous_check
            && is_qualifier(previous_check)
        {
            previous_check = previous.previous_non_comment();
        }

        let is_right_qualifier = previous_check.is_some_and(|previous| {
            if previous.is((Kind::RParen, Kind::RBrace)) {
                return true;
            }
            if previous.is(TT::TemplateCloser) {
                return !(previous.closes_template_declaration.get()
                    || previous.closes_requires_clause.get());
            }
            previous.is((TT::PointerOrReference, Kind::Identifier, Kind::KwAuto))
                || previous.is((Kind::Star, Kind::Amp, Kind::Ampamp))
        });

        let mut last_qualifier = tok;
        while let Some(current) = next
            && is_qualifier(next)
        {
            last_qualifier = current;
            next = current.next_non_comment();
        }

        let Some(next) = next else {
            return tok;
        };
        if last_qualifier.is((Kind::KwConst, Kind::KwVolatile))
            && next.is((Kw::Override, Kw::Final))
        {
            return tok;
        }

        if is_right_qualifier {
            if !last_qualifier.same(tok) {
                self.rotate(fixes, tok, last_qualifier, false);
            }
            return tok;
        }

        let Some(mut type_token) = last_qualifier.next_non_comment() else {
            return tok;
        };

        if type_token.is_possible_macro(false) || is_a_name_without_a_type(tok, type_token) {
            return tok;
        }

        if type_token.is_type_name(&self.lang) {
            if type_token.is((Kind::KwDecltype, Kind::KwTypeof, Kind::KwUAtomic)) {
                return tok;
            }

            let mut last_specifier = type_token;
            while let Some(following) = last_specifier.next_non_comment()
                && is_qualifier_or_type(Some(following), &self.lang)
            {
                last_specifier = following;
            }

            self.rotate(fixes, tok, last_specifier, false);
            return last_specifier;
        }

        if previous_check.is_some_and(|previous| previous.is_type_name(&self.lang)) {
            if !last_qualifier.same(tok) {
                self.rotate(fixes, tok, last_qualifier, false);
            }
            return tok;
        }

        if type_token.is(Kind::KwTypename) {
            let Some(following) = type_token.next_non_comment() else {
                return tok;
            };
            type_token = following;
        }

        if type_token.is(Kind::Coloncolon) {
            let Some(mut following) = type_token.next_non_comment() else {
                return tok;
            };
            if following.is(Kind::KwTemplate) {
                let Some(after_template) = following.next_non_comment() else {
                    return tok;
                };
                following = after_template;
            }
            type_token = following;
        }

        if type_token.is((Kind::KwStruct, Kind::KwClass)) {
            return tok;
        }

        if type_token.is((Kind::KwAuto, Kind::Identifier)) {
            let mut following = type_token.next_non_comment();
            while let Some(current) = following {
                let end = if current.is(TT::TemplateOpener) {
                    current.matching()
                } else if current.starts_sequence((Kind::Coloncolon, Kind::Identifier)) {
                    current.next_non_comment()
                } else if current.starts_sequence((
                    Kind::Coloncolon,
                    Kind::KwTemplate,
                    Kind::Identifier,
                )) {
                    current
                        .next_non_comment()
                        .and_then(FormatToken::next_non_comment)
                } else {
                    break;
                };
                let Some(end) = end else {
                    return tok;
                };
                type_token = end;
                following = type_token.next_non_comment();
            }

            if let Some(following) = following
                && following.is(Kind::KwAuto)
            {
                type_token = following;
            }

            while let Some(following) = type_token.next_non_comment()
                && is_qualifier(Some(following))
            {
                type_token = following;
            }

            if !may_cross(tok, type_token, self.names) {
                return tok;
            }
            let mut qualifier = qualifier_text(self.qualifier).to_owned();
            if type_token.nxt().is_some_and(|next| {
                next.has_ident.get() && next.ws_start.get() == next.ws_end.get()
            }) {
                qualifier.push(' ');
            }
            insert_qualifier_after(fixes, type_token, &qualifier);
            if let Some(following) = tok.nxt() {
                replace(
                    fixes,
                    tok.start_of_non_whitespace(),
                    following.start_of_non_whitespace(),
                    String::new(),
                );
            }
        }

        tok
    }

    fn analyze_left<'a>(&self, fixes: &mut Replacements, tok: Tok<'a>) -> Tok<'a> {
        if tok.is_not(self.qualifier) || tok.previous_non_comment().is_none() {
            return tok;
        }

        let mut type_token = tok.previous_non_comment();
        while let Some(current) = type_token
            && is_qualifier(type_token)
        {
            type_token = current.previous_non_comment();
        }

        let mut type_token = match type_token {
            Some(type_token)
                if !(type_token.is_pointer_or_reference()
                    || type_token.is((Kind::Star, Kind::Amp, Kind::Ampamp))
                    || type_token.closes_requires_clause.get()
                    || type_token.closes_template_declaration.get()
                    || type_token.is(Kind::RSquare)) =>
            {
                type_token
            }
            _ => {
                let mut first_qualifier = tok;
                while let Some(previous) = first_qualifier.previous_non_comment()
                    && is_configured_qualifier(Some(previous), self.configured)
                {
                    first_qualifier = previous;
                }
                if !first_qualifier.same(tok) {
                    self.rotate(fixes, first_qualifier, tok, true);
                }
                return tok;
            }
        };

        if type_token.is_possible_macro(false) {
            return tok;
        }

        if type_token.is_type_name(&self.lang) {
            let mut previous = type_token.prev();
            while let Some(coloncolon) = previous
                && coloncolon.is(Kind::Coloncolon)
            {
                type_token = coloncolon;
                let Some(name) = coloncolon.prev().filter(|name| name.is(Kind::Identifier)) else {
                    break;
                };
                type_token = name;
                previous = name.prev();
            }
            let mut last_specifier = type_token;
            while let Some(preceding) = last_specifier.previous_non_comment()
                && is_configured_qualifier_or_type(Some(preceding), self.configured, &self.lang)
            {
                last_specifier = preceding;
            }

            self.rotate(fixes, last_specifier, tok, true);
            return tok;
        }

        if type_token.is((Kind::KwAuto, Kind::Identifier, TT::TemplateCloser)) {
            while !is_start_of_type(type_token) {
                let preceding = if type_token.is(TT::TemplateCloser) {
                    type_token
                        .matching()
                        .and_then(FormatToken::previous_non_comment)
                } else {
                    start_of_nested_name(type_token)
                };
                let Some(preceding) = preceding else {
                    return tok;
                };
                type_token = preceding;
            }

            let mut previous = type_token.previous_non_comment();
            while let Some(current) = previous
                && (is_configured_qualifier(previous, self.configured)
                    || current.is(Kind::KwTypename))
            {
                type_token = current;
                previous = type_token.previous_non_comment();
            }

            if previous.is_none_or_not((Kind::KwStruct, Kind::KwClass, Kind::KwEnum, Kind::KwUnion))
                && may_cross(type_token, tok, self.names)
            {
                insert_qualifier_before(fixes, type_token, qualifier_text(self.qualifier));
                remove_token(fixes, tok);
            }
        }

        tok
    }
}

fn is_start_of_type(tok: Tok<'_>) -> bool {
    if tok.is(TT::TemplateCloser) {
        return false;
    }
    let Some(previous) = tok.previous_non_comment() else {
        return true;
    };
    if tok.is(Kind::Identifier) && previous.is(Kind::Coloncolon) {
        return false;
    }
    if tok.is(Kind::Identifier)
        && previous.is(Kind::KwTemplate)
        && previous.previous_non_comment().is(Kind::Coloncolon)
    {
        return false;
    }
    !tok.ends_sequence((Kind::KwAuto, Kind::Identifier))
}

fn start_of_nested_name(tok: Tok<'_>) -> Option<Tok<'_>> {
    let mut start = tok;
    if let Some(template) = start.previous_non_comment()
        && template.is(Kind::KwTemplate)
    {
        start = template;
    }
    let coloncolon = start.previous_non_comment()?;
    coloncolon
        .previous_non_comment()
        .filter(|name| name.is((TT::TemplateCloser, Kind::Identifier)))
        .or(Some(coloncolon))
}

impl Analyzer for LeftRightQualifierAlignmentFixer<'_> {
    fn analyze<'a>(
        &mut self,
        _context: &Context<'a, '_>,
        _style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        let mut fixes = Replacements::default();
        self.fix_qualifier_alignment(lines, &mut fixes);
        (fixes, 0)
    }
}
