use std::mem;
use std::rc::Rc;

use crate::syntax::ast::token::{self, Delimiter, Token};
use crate::syntax::span::{DUMMY_SP, Span};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum TokenTree {
    Token(Token, Spacing),
    Delimited(DelimSpan, DelimSpacing, Delimiter, TokenStream),
}

impl TokenTree {
    pub(crate) fn span(&self) -> Span {
        match self {
            TokenTree::Token(token, _) => token.span,
            TokenTree::Delimited(sp, ..) => sp.entire(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Spacing {
    Alone,

    Joint,

    JointHidden,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TokenStream(Rc<Vec<TokenTree>>);

impl TokenStream {
    pub(crate) fn new(tts: Vec<TokenTree>) -> TokenStream {
        Self(Rc::new(tts))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn get(&self, index: usize) -> Option<&TokenTree> {
        self.0.get(index)
    }

    pub(crate) fn iter(&self) -> TokenStreamIter<'_> {
        TokenStreamIter::new(self)
    }
}

impl FromIterator<TokenTree> for TokenStream {
    fn from_iter<I: IntoIterator<Item = TokenTree>>(iter: I) -> Self {
        TokenStream::new(iter.into_iter().collect::<Vec<TokenTree>>())
    }
}

#[derive(Clone)]
pub(crate) struct TokenStreamIter<'t>(std::slice::Iter<'t, TokenTree>);

impl<'t> TokenStreamIter<'t> {
    fn new(stream: &'t TokenStream) -> Self {
        TokenStreamIter(stream.0.as_slice().iter())
    }

    pub(crate) fn peek(&self) -> Option<&'t TokenTree> {
        self.0.as_slice().first()
    }
}

impl<'t> Iterator for TokenStreamIter<'t> {
    type Item = &'t TokenTree;

    fn next(&mut self) -> Option<&'t TokenTree> {
        self.0.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

#[derive(Clone, Debug)]
struct TokenTreeCursor {
    stream: TokenStream,
    next_idx: usize,
}

impl TokenTreeCursor {
    #[inline]
    fn new(stream: TokenStream) -> Self {
        TokenTreeCursor {
            stream,
            next_idx: 0,
        }
    }

    #[inline]
    fn curr(&self) -> Option<&TokenTree> {
        debug_assert!(self.next_idx > 0);
        self.stream.get(self.next_idx - 1)
    }

    #[inline]
    fn next(&self) -> Option<&TokenTree> {
        self.stream.get(self.next_idx)
    }

    #[inline]
    fn look_ahead(&self, n: usize) -> Option<&TokenTree> {
        assert_ne!(n, 0);
        self.stream.get(self.next_idx + (n - 1))
    }

    #[inline]
    fn bump(&mut self) {
        self.next_idx += 1;
    }

    #[inline]
    fn bump_to_end(&mut self) {
        self.next_idx = self.stream.len();
    }
}

#[derive(Clone, Debug)]
pub(crate) struct TokenCursor {
    curr: TokenTreeCursor,

    stack: Vec<TokenTreeCursor>,
}

impl TokenCursor {
    #[inline]
    pub(crate) fn new(stream: TokenStream) -> Self {
        TokenCursor {
            curr: TokenTreeCursor::new(stream),
            stack: vec![],
        }
    }

    #[inline]
    pub(crate) fn look_ahead(&self, n: usize) -> Option<&TokenTree> {
        self.curr.look_ahead(n)
    }

    #[inline]
    pub(crate) fn clone_enclosing_delim(&self) -> Option<TokenTree> {
        self.stack.last()?.curr().cloned()
    }

    #[inline]
    pub(crate) fn bump_to_end(&mut self) {
        self.curr.bump_to_end()
    }

    #[inline]
    pub(crate) fn depth(&self) -> usize {
        self.stack.len()
    }

    #[inline]
    pub(crate) fn parent_delim_and_span(&self) -> Option<(Delimiter, DelimSpan)> {
        if let Some(last) = self.stack.last()
            && let Some(TokenTree::Delimited(span, _, delim, _)) = last.curr()
        {
            Some((*delim, *span))
        } else {
            None
        }
    }

    pub(crate) fn next_and_bump(&mut self) -> (Token, Spacing) {
        if let Some(tree) = self.curr.next() {
            match tree {
                &TokenTree::Token(token, spacing) => {
                    debug_assert!(!token.kind.is_delim());
                    let res = (token, spacing);
                    self.curr.bump();
                    return res;
                }
                &TokenTree::Delimited(sp, spacing, delim, ref tts) => {
                    let trees = TokenTreeCursor::new(tts.clone());
                    self.curr.bump();
                    self.stack.push(mem::replace(&mut self.curr, trees));
                    return (
                        Token::new(delim.as_open_token_kind(), sp.open),
                        spacing.open,
                    );
                }
            };
        } else if let Some(parent) = self.stack.pop() {
            let close = match parent.curr() {
                Some(&TokenTree::Delimited(span, spacing, delim, _)) => (
                    Token::new(delim.as_close_token_kind(), span.close),
                    spacing.close,
                ),
                _ => (Token::new(token::Eof, DUMMY_SP), Spacing::Alone),
            };
            self.curr = parent;
            return close;
        } else {
            return (Token::new(token::Eof, DUMMY_SP), Spacing::Alone);
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DelimSpan {
    pub(crate) open: Span,
    pub(crate) close: Span,
}

impl DelimSpan {
    pub(crate) fn from_single(sp: Span) -> Self {
        DelimSpan {
            open: sp,
            close: sp,
        }
    }

    pub(crate) fn from_pair(open: Span, close: Span) -> Self {
        DelimSpan { open, close }
    }

    pub(crate) fn dummy() -> Self {
        Self::from_single(DUMMY_SP)
    }

    pub(crate) fn entire(self) -> Span {
        self.open.with_hi(self.close.hi())
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DelimSpacing {
    pub(crate) open: Spacing,
    pub(crate) close: Spacing,
}

impl DelimSpacing {
    pub(crate) fn new(open: Spacing, close: Spacing) -> DelimSpacing {
        DelimSpacing { open, close }
    }
}
