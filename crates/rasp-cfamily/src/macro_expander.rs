/*! Expansion of the macros given in the style, ported from `clang/lib/Format/MacroExpander.cpp`
and `clang/lib/Format/Macros.h` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use rustc_hash::{FxHashMap, FxHashSet};

use crate::kinds::Kind;
use crate::lexer::lex_macro_definition;
use crate::style::FormatStyle;
use crate::token::{Arenas, MacroExpansion, MacroRole, Tok};

struct Definition<'a> {
    name: &'a str,
    params: Vec<Tok<'a>>,
    body: Vec<Tok<'a>>,
    arg_map: FxHashMap<&'a str, usize>,
    object_like: bool,
}

struct DefinitionParser<'a, 't> {
    tokens: &'t [Tok<'a>],
    position: usize,
    current: Tok<'a>,
    definition: Definition<'a>,
}

impl<'a, 't> DefinitionParser<'a, 't> {
    fn new(tokens: &'t [Tok<'a>]) -> Option<Self> {
        let current = *tokens.first()?;
        Some(Self {
            tokens,
            position: 0,
            current,
            definition: Definition {
                name: current.text.get(),
                params: Vec::new(),
                body: Vec::new(),
                arg_map: FxHashMap::default(),
                object_like: true,
            },
        })
    }

    fn parse(mut self) -> Option<Definition<'a>> {
        if self.current.is_not(Kind::Identifier) {
            return None;
        }
        self.next_token();
        if self.current.is(Kind::LParen) {
            self.definition.object_like = false;
            if !self.parse_params() {
                return None;
            }
        }
        self.parse_expansion().then_some(self.definition)
    }

    fn parse_params(&mut self) -> bool {
        self.next_token();
        while self.current.is(Kind::Identifier) {
            let index = self.definition.params.len();
            self.definition.params.push(self.current);
            self.definition
                .arg_map
                .insert(self.current.text.get(), index);
            self.next_token();
            if self.current.is_not(Kind::Comma) {
                break;
            }
            self.next_token();
        }
        if self.current.is_not(Kind::RParen) {
            return false;
        }
        self.next_token();
        true
    }

    fn parse_expansion(&mut self) -> bool {
        if self.current.is_none_of((Kind::Equal, Kind::Eof)) {
            return false;
        }
        if self.current.is(Kind::Equal) {
            self.next_token();
        }
        self.parse_tail();
        true
    }

    fn parse_tail(&mut self) {
        while self.current.is_not(Kind::Eof) {
            self.definition.body.push(self.current);
            if self.position + 1 >= self.tokens.len() {
                return;
            }
            self.next_token();
        }
        self.definition.body.push(self.current);
    }

    fn next_token(&mut self) {
        if let Some(next) = self.tokens.get(self.position + 1) {
            self.position += 1;
            self.current = next;
        }
        self.current.finalized.set(true);
    }
}

pub struct MacroExpander<'a> {
    arenas: &'a Arenas<'a>,
    function_like: FxHashMap<&'a str, FxHashMap<usize, Definition<'a>>>,
    object_like: FxHashMap<&'a str, Definition<'a>>,
}

impl<'a> MacroExpander<'a> {
    pub fn new(arenas: &'a Arenas<'a>, style: &FormatStyle, first_offset: u32) -> Self {
        let mut expander = Self {
            arenas,
            function_like: FxHashMap::default(),
            object_like: FxHashMap::default(),
        };
        let mut offset = first_offset;
        for definition in &style.macros {
            let text = arenas.string(definition.clone());
            expander.parse_definition(text, offset, style);
            offset = offset
                .saturating_add(u32::try_from(text.len()).unwrap_or(u32::MAX))
                .saturating_add(2);
        }
        expander
    }

    fn parse_definition(&mut self, text: &'a str, offset: u32, style: &FormatStyle) {
        let tokens = lex_macro_definition(self.arenas, text, offset, style);
        let Some(definition) = DefinitionParser::new(&tokens).and_then(DefinitionParser::parse)
        else {
            return;
        };
        if definition.object_like {
            self.object_like.insert(definition.name, definition);
        } else {
            self.function_like
                .entry(definition.name)
                .or_default()
                .insert(definition.params.len(), definition);
        }
    }

    pub fn defined(&self, name: &str) -> bool {
        self.function_like.contains_key(name) || self.object_like.contains_key(name)
    }

    pub fn object_like(&self, name: &str) -> bool {
        self.object_like.contains_key(name)
    }

    pub fn has_arity(&self, name: &str, arity: usize) -> bool {
        self.function_like
            .get(name)
            .is_some_and(|overloads| overloads.contains_key(&arity))
    }

    pub fn expand(&self, id: Tok<'a>, args: Option<&[Vec<Tok<'a>>]>) -> Vec<Tok<'a>> {
        let name = id.text.get();
        let definition = match args {
            Some(args) => self
                .function_like
                .get(name)
                .and_then(|overloads| overloads.get(&args.len())),
            None => self.object_like.get(name),
        };
        let Some(definition) = definition else {
            return Vec::new();
        };
        let args = args.unwrap_or_default();
        let mut result: Vec<Tok<'a>> = Vec::new();
        let mut expanded_args: FxHashSet<&str> = FxHashSet::default();
        for tok in &definition.body {
            if tok.is(Kind::Identifier)
                && expanded_args.insert(tok.text.get())
                && let Some(index) = definition.arg_map.get(tok.text.get())
            {
                for arg in args.get(*index).into_iter().flatten() {
                    arg.macro_ctx
                        .borrow_mut()
                        .get_or_insert_with(|| Box::new(new_expansion(MacroRole::ExpandedArg)))
                        .expanded_from
                        .push(id);
                    result.push(arg);
                }
                continue;
            }
            let new = self.arenas.new_token();
            new.copy_from(tok);
            let mut expansion = new_expansion(MacroRole::Hidden);
            expansion.expanded_from.push(id);
            *new.macro_ctx.borrow_mut() = Some(Box::new(expansion));
            result.push(new);
        }
        if let [.., last, _] = result.as_slice() {
            if let Some(first) = result.first()
                && let Some(expansion) = first.macro_ctx.borrow_mut().as_mut()
            {
                expansion.start_of_expansion += 1;
            }
            if let Some(expansion) = last.macro_ctx.borrow_mut().as_mut() {
                expansion.end_of_expansion += 1;
            }
        } else if let [only] = result.as_slice()
            && let Some(expansion) = only.macro_ctx.borrow_mut().as_mut()
        {
            expansion.start_of_expansion = 1;
            expansion.end_of_expansion = 1;
        }
        result
    }
}

const fn new_expansion<'a>(role: MacroRole) -> MacroExpansion<'a> {
    MacroExpansion {
        role,
        expanded_from: Vec::new(),
        start_of_expansion: 0,
        end_of_expansion: 0,
    }
}
