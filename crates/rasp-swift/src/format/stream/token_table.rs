use crate::syntax::{Raw, RawToken, TokenSyntax, Trivia};

pub struct TokenTable<'a> {
    tokens: Vec<&'a RawToken<'a>>,
    ordinals: Vec<u32>,
}

impl<'a> TokenTable<'a> {
    pub fn new(root: Raw<'a>) -> Self {
        let mut table = Self {
            tokens: Vec::new(),
            ordinals: Vec::with_capacity(root.node_count as usize),
        };
        table.add(root);
        table
    }

    fn add(&mut self, raw: Raw<'a>) {
        self.ordinals.push(self.tokens.len() as u32);
        match raw.token() {
            Some(token) => self.tokens.push(token),
            None => {
                for child in raw.children().iter().flatten() {
                    self.add(child);
                }
            }
        }
    }

    pub fn previous_trailing_trivia(&self, token: TokenSyntax<'a>) -> Option<Trivia<'a>> {
        let previous = self.ordinal(token).checked_sub(1)?;
        self.tokens.get(previous).map(|previous| previous.trailing)
    }

    pub fn next_leading_trivia(&self, token: TokenSyntax<'a>) -> Trivia<'a> {
        self.tokens
            .get(self.ordinal(token) + 1)
            .map_or(&[], |next| next.leading)
    }

    fn ordinal(&self, token: TokenSyntax<'a>) -> usize {
        let ordinal = self.ordinals.get(token.id() as usize);
        if ordinal.is_none() {
            token.arena().report_broken_tree();
        }
        ordinal.map_or(0, |ordinal| *ordinal as usize)
    }
}
