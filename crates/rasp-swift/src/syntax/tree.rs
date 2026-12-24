use std::fmt;

use super::trivia::{escaped, trivia_len};
use super::{Keyword, Kinds, SyntaxKind, TokenKind, Trivia, TriviaPiece, trivia_text};
use crate::arena::Arena;

pub type Raw<'a> = &'a RawNode<'a>;

#[derive(Clone, Copy, Debug)]
pub struct RawToken<'a> {
    pub kind: TokenKind,
    pub keyword: Option<Keyword>,
    pub present: bool,
    pub text: &'a str,
    pub leading: Trivia<'a>,
    pub trailing: Trivia<'a>,
}

#[derive(Clone, Copy, Debug)]
pub enum RawData<'a> {
    Token(RawToken<'a>),
    Layout(&'a [Option<Raw<'a>>]),
}

#[derive(Clone, Copy, Debug)]
pub struct RawNode<'a> {
    pub kind: SyntaxKind,
    pub data: RawData<'a>,
    pub byte_len: u32,
    pub node_count: u32,
    pub depth: u32,
    pub kinds: Kinds,
}

const MISSING_TOKEN: RawToken<'static> = RawToken {
    kind: TokenKind::Unknown,
    keyword: None,
    present: false,
    text: "",
    leading: &[],
    trailing: &[],
};

impl<'a> RawNode<'a> {
    pub const fn token(&self) -> Option<&RawToken<'a>> {
        match &self.data {
            RawData::Token(token) => Some(token),
            RawData::Layout(_) => None,
        }
    }

    pub const fn children(&self) -> &'a [Option<Raw<'a>>] {
        match self.data {
            RawData::Token(_) => &[],
            RawData::Layout(children) => children,
        }
    }

    fn first_present_token(&self) -> Option<&RawToken<'a>> {
        match &self.data {
            RawData::Token(token) => token.present.then_some(token),
            RawData::Layout(children) => children
                .iter()
                .flatten()
                .find_map(|child| child.first_present_token()),
        }
    }

    fn last_present_token(&self) -> Option<&RawToken<'a>> {
        match &self.data {
            RawData::Token(token) => token.present.then_some(token),
            RawData::Layout(children) => children
                .iter()
                .flatten()
                .rev()
                .find_map(|child| child.last_present_token()),
        }
    }

    pub fn write_to(&self, out: &mut String) {
        match &self.data {
            RawData::Token(token) => {
                if token.present {
                    for piece in token.leading {
                        piece.write_to(out);
                    }
                    out.push_str(token.text);
                    for piece in token.trailing {
                        piece.write_to(out);
                    }
                }
            }
            RawData::Layout(children) => {
                for child in children.iter().flatten() {
                    child.write_to(out);
                }
            }
        }
    }
}

impl Arena {
    pub fn raw_token<'a>(&'a self, token: RawToken<'a>) -> Raw<'a> {
        let byte_len = if token.present {
            trivia_len(token.leading) + token.text.len() + trivia_len(token.trailing)
        } else {
            0
        };
        self.alloc(RawNode {
            kind: SyntaxKind::Token,
            data: RawData::Token(token),
            byte_len: byte_len as u32,
            node_count: 1,
            depth: 1,
            kinds: if token.kind == TokenKind::Semicolon {
                Kinds::SEMICOLON
            } else {
                Kinds::NONE
            },
        })
    }

    pub fn raw_layout<'a>(&'a self, kind: SyntaxKind, children: &[Option<Raw<'a>>]) -> Raw<'a> {
        let children = self.slice(children);
        let (mut byte_len, mut node_count, mut deepest) = (0, 1, 0);
        let mut kinds = Kinds::one(kind);
        for child in children.iter().flatten() {
            byte_len += child.byte_len;
            node_count += child.node_count;
            deepest = deepest.max(child.depth);
            kinds = kinds.with(child.kinds);
        }
        let folded = if kind == SyntaxKind::ExprList {
            children.len() as u32
        } else {
            0
        };
        self.alloc(RawNode {
            kind,
            data: RawData::Layout(children),
            byte_len,
            node_count,
            depth: deepest + folded + 1,
            kinds,
        })
    }

    pub fn root<'a>(&'a self, raw: Raw<'a>) -> Syntax<'a> {
        Syntax(self.alloc(Red {
            raw,
            arena: self,
            parent: None,
            id: 0,
            offset: 0,
            index: 0,
        }))
    }

    pub fn set_child<'a>(
        &self,
        children: &mut [Option<Raw<'a>>],
        index: usize,
        child: Option<Raw<'a>>,
    ) {
        match children.get_mut(index) {
            Some(slot) => *slot = child,
            None => self.report_broken_tree(),
        }
    }

    pub fn node<'a, T: SyntaxNode<'a>>(
        &'a self,
        kind: SyntaxKind,
        children: &[Option<Raw<'a>>],
    ) -> T {
        self.root(self.raw_layout(kind, children)).checked()
    }

    pub fn token<'a>(
        &'a self,
        kind: TokenKind,
        text: &'a str,
        leading: Trivia<'a>,
        trailing: Trivia<'a>,
    ) -> TokenSyntax<'a> {
        TokenSyntax(self.root(self.raw_token(RawToken {
            kind,
            keyword: None,
            present: true,
            text,
            leading,
            trailing,
        })))
    }

    pub fn punctuation<'a>(
        &'a self,
        kind: TokenKind,
        leading: Trivia<'a>,
        trailing: Trivia<'a>,
    ) -> TokenSyntax<'a> {
        self.token(
            kind,
            kind.default_text().unwrap_or_default(),
            leading,
            trailing,
        )
    }

    pub fn keyword<'a>(
        &'a self,
        keyword: Keyword,
        leading: Trivia<'a>,
        trailing: Trivia<'a>,
    ) -> TokenSyntax<'a> {
        TokenSyntax(self.root(self.raw_token(RawToken {
            kind: TokenKind::Keyword,
            keyword: Some(keyword),
            present: true,
            text: keyword.text(),
            leading,
            trailing,
        })))
    }
}

#[derive(Clone, Copy)]
struct Red<'a> {
    raw: Raw<'a>,
    arena: &'a Arena,
    parent: Option<Syntax<'a>>,
    id: u32,
    offset: u32,
    index: u32,
}

#[derive(Clone, Copy)]
pub struct Syntax<'a>(&'a Red<'a>);

pub trait SyntaxNode<'a>: Copy {
    fn can_cast(kind: SyntaxKind) -> bool;
    fn cast_unchecked(node: Syntax<'a>) -> Self;
    fn syntax(self) -> Syntax<'a>;

    fn cast(node: Syntax<'a>) -> Option<Self> {
        Self::can_cast(node.kind()).then(|| Self::cast_unchecked(node))
    }
}

pub trait SyntaxNodeOfKind<'a>: SyntaxNode<'a> {
    const KIND: SyntaxKind;
}

pub trait SyntaxCollection<'a>: SyntaxNode<'a> {
    type Element: SyntaxNode<'a>;

    fn iter(self) -> impl Iterator<Item = Self::Element> {
        self.syntax().children().map(Self::Element::cast_unchecked)
    }

    fn len(self) -> usize {
        self.syntax().raw().children().len()
    }

    fn is_empty(self) -> bool {
        self.len() == 0
    }

    fn first(self) -> Option<Self::Element> {
        self.syntax().child_as(0)
    }

    fn last(self) -> Option<Self::Element> {
        self.syntax().child_as(self.len().checked_sub(1)?)
    }

    fn only(self) -> Option<Self::Element> {
        if self.len() == 1 { self.first() } else { None }
    }

    fn with_elements(self, elements: &[Self::Element]) -> Self {
        let raws: Vec<_> = elements.iter().map(|e| Some(e.syntax().raw())).collect();
        self.syntax().arena().node(self.syntax().kind(), &raws)
    }
}

impl<'a> SyntaxNode<'a> for Syntax<'a> {
    fn can_cast(_: SyntaxKind) -> bool {
        true
    }

    fn cast_unchecked(node: Self) -> Self {
        node
    }

    fn syntax(self) -> Self {
        self
    }
}

impl PartialEq for Syntax<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id && std::ptr::eq(self.0.raw, other.0.raw)
    }
}

impl Eq for Syntax<'_> {}

impl std::hash::Hash for Syntax<'_> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.id.hash(state);
    }
}

impl fmt::Debug for Syntax<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}({:?})", self.kind().name(), self.description())
    }
}

impl<'a> Syntax<'a> {
    pub const fn raw(self) -> Raw<'a> {
        self.0.raw
    }

    pub const fn arena(self) -> &'a Arena {
        self.0.arena
    }

    pub const fn kind(self) -> SyntaxKind {
        self.0.raw.kind
    }

    pub const fn id(self) -> u32 {
        self.0.id
    }

    pub const fn index_in_parent(self) -> usize {
        self.0.index as usize
    }

    pub const fn parent(self) -> Option<Self> {
        self.0.parent
    }

    pub fn ancestors(self) -> impl Iterator<Item = Self> {
        std::iter::successors(self.parent(), |node| node.parent())
    }

    pub fn ancestors_or_self(self) -> impl Iterator<Item = Self> {
        std::iter::successors(Some(self), |node| node.parent())
    }

    pub fn root(self) -> Self {
        self.ancestors_or_self().last().unwrap_or(self)
    }

    pub fn is<T: SyntaxNode<'a>>(self) -> bool {
        T::can_cast(self.kind())
    }

    pub fn as_<T: SyntaxNode<'a>>(self) -> Option<T> {
        T::cast(self)
    }

    pub fn detached(self) -> Self {
        self.0.arena.root(self.0.raw)
    }

    fn make_child(self, raw: Raw<'a>, id: u32, offset: u32, index: u32) -> Self {
        Self(self.0.arena.alloc(Red {
            raw,
            arena: self.0.arena,
            parent: Some(self),
            id,
            offset,
            index,
        }))
    }

    pub fn child(self, index: usize) -> Option<Self> {
        let children = self.0.raw.children();
        let raw = (*children.get(index)?)?;
        let (mut id, mut offset) = (self.0.id + 1, self.0.offset);
        for sibling in children.get(..index)?.iter().flatten() {
            id += sibling.node_count;
            offset += sibling.byte_len;
        }
        Some(self.make_child(raw, id, offset, index as u32))
    }

    pub fn child_as<T: SyntaxNode<'a>>(self, index: usize) -> Option<T> {
        self.child(index).and_then(T::cast)
    }

    fn checked<T: SyntaxNode<'a>>(self) -> T {
        if !T::can_cast(self.kind()) {
            self.0.arena.report_broken_tree();
        }
        T::cast_unchecked(self)
    }

    pub fn required_child<T: SyntaxNode<'a>>(self, index: usize) -> T {
        self.child(index)
            .unwrap_or_else(|| self.missing_child(index))
            .checked()
    }

    #[cold]
    fn missing_child(self, index: usize) -> Self {
        let arena = self.0.arena;
        arena.report_broken_tree();
        self.make_child(
            arena.raw_token(MISSING_TOKEN),
            self.0.id,
            self.0.offset,
            index as u32,
        )
    }

    pub fn children(self) -> impl Iterator<Item = Self> {
        self.children_with(Kinds::ALL)
    }

    pub fn children_with(self, kinds: Kinds) -> impl Iterator<Item = Self> {
        let is_wanted = move |raw: Raw<'_>| kinds == Kinds::ALL || raw.kinds.may_share(kinds);
        let (mut id, mut offset) = (self.0.id + 1, self.0.offset);
        self.0
            .raw
            .children()
            .iter()
            .enumerate()
            .filter_map(move |(index, raw)| {
                let raw = (*raw)?;
                let child = is_wanted(raw).then(|| self.make_child(raw, id, offset, index as u32));
                id += raw.node_count;
                offset += raw.byte_len;
                child
            })
    }

    pub fn next_sibling(self) -> Option<Self> {
        let parent = self.0.parent?;
        let siblings = parent.0.raw.children();
        let id = self.0.id + self.0.raw.node_count;
        let offset = self.0.offset + self.0.raw.byte_len;
        let start = self.index_in_parent() + 1;
        let mut following = siblings.get(start..)?.iter().zip(start..);
        following.find_map(|(raw, index)| {
            raw.map(|raw| parent.make_child(raw, id, offset, index as u32))
        })
    }

    pub fn previous_sibling(self) -> Option<Self> {
        let parent = self.0.parent?;
        let siblings = parent.0.raw.children();
        let preceding = siblings.get(..self.index_in_parent())?.iter().enumerate();
        preceding.rev().find_map(|(index, raw)| {
            raw.map(|raw| {
                parent.make_child(
                    raw,
                    self.0.id - raw.node_count,
                    self.0.offset - raw.byte_len,
                    index as u32,
                )
            })
        })
    }

    pub fn with(self, index: usize, child: Option<Self>) -> Self {
        let arena = self.0.arena;
        let mut children = self.0.raw.children().to_vec();
        arena.set_child(&mut children, index, child.map(|node| node.0.raw));
        arena.root(arena.raw_layout(self.kind(), &children))
    }

    pub fn replacing_self(self, raw: Raw<'a>) -> Self {
        let arena = self.0.arena;
        let Some(parent) = self.0.parent else {
            return arena.root(raw);
        };
        let mut children = parent.0.raw.children().to_vec();
        arena.set_child(&mut children, self.index_in_parent(), Some(raw));
        parent
            .replacing_self(arena.raw_layout(parent.kind(), &children))
            .make_child(raw, self.0.id, self.0.offset, self.0.index)
    }

    pub fn first_token(self) -> Option<TokenSyntax<'a>> {
        if let Some(token) = self.0.raw.token() {
            return token.present.then_some(TokenSyntax(self));
        }
        self.children().find_map(Self::first_token)
    }

    pub fn last_token(self) -> Option<TokenSyntax<'a>> {
        if let Some(token) = self.0.raw.token() {
            return token.present.then_some(TokenSyntax(self));
        }
        let children = self.0.raw.children();
        let mut id = self.0.id + self.0.raw.node_count;
        let mut offset = self.0.offset + self.0.raw.byte_len;
        for (index, raw) in children.iter().enumerate().rev() {
            let Some(raw) = *raw else { continue };
            id -= raw.node_count;
            offset -= raw.byte_len;
            let child = self.make_child(raw, id, offset, index as u32);
            if let Some(token) = child.last_token() {
                return Some(token);
            }
        }
        None
    }

    pub fn next_token(self) -> Option<TokenSyntax<'a>> {
        self.ancestors_or_self().find_map(|node| {
            std::iter::successors(node.next_sibling(), |sibling| sibling.next_sibling())
                .find_map(Self::first_token)
        })
    }

    pub fn previous_token(self) -> Option<TokenSyntax<'a>> {
        self.ancestors_or_self().find_map(|node| {
            std::iter::successors(node.previous_sibling(), |sibling| {
                sibling.previous_sibling()
            })
            .find_map(Self::last_token)
        })
    }

    pub fn tokens(self) -> impl Iterator<Item = TokenSyntax<'a>> {
        let end = self.end_position();
        let last = self.last_token();
        std::iter::successors(self.first_token(), move |token| {
            if Some(*token) == last {
                return None;
            }
            token.next_token().filter(|next| next.position() <= end)
        })
    }

    pub const fn position(self) -> usize {
        self.0.offset as usize
    }

    pub const fn end_position(self) -> usize {
        (self.0.offset + self.0.raw.byte_len) as usize
    }

    pub fn start_position(self) -> usize {
        self.position() + trivia_len(self.leading_trivia())
    }

    pub fn end_position_before_trailing_trivia(self) -> usize {
        self.end_position() - trivia_len(self.trailing_trivia())
    }

    pub fn leading_trivia(self) -> Trivia<'a> {
        self.0
            .raw
            .first_present_token()
            .map_or(&[], |token| token.leading)
    }

    pub fn trailing_trivia(self) -> Trivia<'a> {
        self.0
            .raw
            .last_present_token()
            .map_or(&[], |token| token.trailing)
    }

    pub fn with_leading_trivia(self, trivia: &[TriviaPiece<'a>]) -> Self {
        self.replacing_token(true, |token, arena| RawToken {
            leading: arena.slice(trivia),
            ..*token
        })
    }

    pub fn with_trailing_trivia(self, trivia: &[TriviaPiece<'a>]) -> Self {
        self.replacing_token(false, |token, arena| RawToken {
            trailing: arena.slice(trivia),
            ..*token
        })
    }

    fn replacing_token(
        self,
        first: bool,
        edit: impl FnOnce(&RawToken<'a>, &'a Arena) -> RawToken<'a>,
    ) -> Self {
        let arena = self.0.arena;
        let found = if first {
            self.first_token()
        } else {
            self.last_token()
        };
        let Some(token) = found else {
            return self;
        };
        let mut raw = arena.raw_token(edit(token.raw_token(), arena));
        let mut node = token.0;
        while node != self {
            let Some(parent) = node.parent() else { break };
            let mut children = parent.0.raw.children().to_vec();
            arena.set_child(&mut children, node.index_in_parent(), Some(raw));
            raw = arena.raw_layout(parent.kind(), &children);
            node = parent;
        }
        arena.root(raw)
    }

    pub fn trimmed(self) -> Self {
        self.with_leading_trivia(&[]).with_trailing_trivia(&[])
    }

    pub fn description(self) -> String {
        let mut out = String::with_capacity(self.0.raw.byte_len as usize);
        self.0.raw.write_to(&mut out);
        out
    }

    pub fn trimmed_description(self) -> String {
        let text = self.description();
        let start = trivia_len(self.leading_trivia());
        let end = text.len() - trivia_len(self.trailing_trivia());
        text.get(start..end).unwrap_or_default().to_owned()
    }

    pub fn dump(self) -> String {
        let mut out = String::new();
        self.dump_into(&mut out, 0);
        out
    }

    fn dump_into(self, out: &mut String, depth: usize) {
        for _ in 0..depth {
            out.push(' ');
        }
        if let Some(token) = self.0.raw.token() {
            if !token.present {
                out.push_str("MISSING ");
            }
            out.push_str(token.kind.label());
            out.push('|');
            escaped(&trivia_text(token.leading), out);
            out.push('|');
            escaped(token.text, out);
            out.push('|');
            escaped(&trivia_text(token.trailing), out);
            out.push('\n');
            return;
        }
        let mut name = self.kind().name().chars();
        out.extend(name.next().map(|initial| initial.to_ascii_lowercase()));
        out.push_str(name.as_str());
        out.push('\n');
        for child in self.children() {
            child.dump_into(out, depth + 1);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct TokenSyntax<'a>(Syntax<'a>);

impl<'a> SyntaxNode<'a> for TokenSyntax<'a> {
    fn can_cast(kind: SyntaxKind) -> bool {
        kind == SyntaxKind::Token
    }

    fn cast_unchecked(node: Syntax<'a>) -> Self {
        Self(node)
    }

    fn syntax(self) -> Syntax<'a> {
        self.0
    }
}

impl<'a> std::ops::Deref for TokenSyntax<'a> {
    type Target = Syntax<'a>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl fmt::Debug for TokenSyntax<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl<'a> TokenSyntax<'a> {
    pub fn raw_token(self) -> &'a RawToken<'a> {
        self.0.0.raw.token().unwrap_or_else(|| {
            self.0.arena().report_broken_tree();
            &MISSING_TOKEN
        })
    }

    pub fn token_kind(self) -> TokenKind {
        self.raw_token().kind
    }

    pub fn keyword(self) -> Option<Keyword> {
        self.raw_token().keyword
    }

    pub fn is_keyword(self, keyword: Keyword) -> bool {
        self.keyword() == Some(keyword)
    }

    pub fn text(self) -> &'a str {
        self.raw_token().text
    }

    pub fn is_present(self) -> bool {
        self.raw_token().present
    }

    pub fn is_missing(self) -> bool {
        !self.is_present()
    }

    fn edited(self, token: RawToken<'a>) -> Self {
        let arena = self.0.arena();
        Self(arena.root(arena.raw_token(token)))
    }

    pub fn with_text(self, kind: TokenKind, text: &str) -> Self {
        self.edited(RawToken {
            kind,
            keyword: None,
            text: self.0.arena().str(text),
            ..*self.raw_token()
        })
    }

    pub fn with_trivia(self, leading: &[TriviaPiece<'a>], trailing: &[TriviaPiece<'a>]) -> Self {
        let arena = self.0.arena();
        self.edited(RawToken {
            leading: arena.slice(leading),
            trailing: arena.slice(trailing),
            ..*self.raw_token()
        })
    }
}
