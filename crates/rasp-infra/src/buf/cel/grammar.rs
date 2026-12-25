/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::antlr::{EOF, Failure, Input, Predictor, Recognizer, Stop, Token};
use super::token::{
    AND, BYTES, COLON, COMMA, DOT, EQUALS, ESCAPED, FALSE, FLOAT, GREATER, IDENTIFIER, IN, INT,
    LEFT_BRACE, LEFT_BRACKET, LEFT_PAREN, MINUS, NOT, NULL, OR, PERCENT, PLUS, QUESTION,
    RIGHT_BRACE, RIGHT_BRACKET, RIGHT_PAREN, SLASH, STAR, STRING, TRUE, Tokens, UINT,
};
use super::tree::{Child, Entries, Key, Name, Shape, Tree};

const STARTS_EXPR: i64 = 135_762_105_344;
const STARTS_ITEM: i64 = 135_763_153_920;
const STARTS_FIELD: i64 = 206_159_478_784;

const START: usize = 0;
const EXPR: usize = 1;
const CONDITIONAL_OR: usize = 2;
const CONDITIONAL_AND: usize = 3;
const RELATION: usize = 4;
const CALC: usize = 5;
const UNARY: usize = 6;
const MEMBER: usize = 7;
const PRIMARY: usize = 8;
const EXPR_LIST: usize = 9;
const LIST_INIT: usize = 10;
const FIELDS: usize = 11;
const OPT_FIELD: usize = 12;
const MAP_ENTRIES: usize = 13;
const ESCAPE_IDENT: usize = 14;
const OPT_EXPR: usize = 15;
const LITERAL: usize = 16;

#[derive(Debug)]
pub(super) struct Grammar<'a> {
    pub(super) base: Recognizer<'a, Tokens>,
}

fn starts(set: i64, kind: i32) -> bool {
    u32::try_from(kind).is_ok_and(|kind| kind < 64 && (set >> kind) & 1 == 1)
}

type Parsed = Result<(), Failure>;

impl<'a> Grammar<'a> {
    pub(super) fn new(tokens: Tokens, predictor: &'a mut Predictor) -> Self {
        Self {
            base: Recognizer::new(tokens, predictor),
        }
    }

    fn rule<T: Default>(
        &mut self,
        rule: usize,
        body: impl FnOnce(&mut Self, &mut T, usize) -> Parsed,
    ) -> Result<T, Stop> {
        self.recursive_rule(rule, None, body)
    }

    fn recursive_rule<T: Default>(
        &mut self,
        rule: usize,
        level: Option<u8>,
        body: impl FnOnce(&mut Self, &mut T, usize) -> Parsed,
    ) -> Result<T, Stop> {
        let mut node = T::default();
        if let Some(level) = level {
            self.base.push_level(level);
        }
        let start = self.base.input.current().at;
        self.base.enter(rule * 2, rule)?;
        if let Err(Failure::Whole(stop)) = body(self, &mut node, start) {
            return Err(stop);
        }
        self.base.settle()?;
        if level.is_some() {
            self.base.pop_level();
        }
        self.base.leave(rule);
        Ok(node)
    }

    fn sync(&mut self, state: usize) -> Result<i32, Failure> {
        self.base.at(state);
        self.base.sync()?;
        Ok(self.base.input.kind())
    }

    fn predict(&mut self, state: usize, decision: usize) -> Result<usize, Failure> {
        self.base.at(state);
        self.base.sync()?;
        self.base.predict(decision)
    }

    fn take(&mut self, state: usize, kind: i32) -> Result<Token, Failure> {
        self.base.at(state);
        self.base.expect(kind)
    }

    fn maybe(&mut self, states: (usize, usize), kind: i32) -> Result<Option<Token>, Failure> {
        if self.sync(states.0)? == kind {
            self.take(states.1, kind).map(Some)
        } else {
            Ok(None)
        }
    }

    pub(super) fn start(&mut self) -> Result<Tree, Stop> {
        self.rule(START, |this, node: &mut Tree, _| {
            this.base.at(34);
            *node = this.expr()?;
            this.take(35, EOF)?;
            Ok(())
        })
    }

    fn expr(&mut self) -> Result<Tree, Stop> {
        self.rule(EXPR, |this, node: &mut Tree, at| {
            this.base.at(37);
            *node = this.logic(false)?;
            if this.sync(43)? == QUESTION {
                let op = this.take(38, QUESTION)?;
                let first = Some(Box::new(std::mem::take(node)));
                *node = Tree {
                    at,
                    shape: Shape::Conditional {
                        op,
                        first,
                        yes: None,
                        no: None,
                    },
                };
                let Shape::Conditional { yes, no, .. } = &mut node.shape else {
                    return Ok(());
                };
                this.base.at(39);
                *yes = Some(Box::new(this.logic(false)?));
                this.take(40, COLON)?;
                this.base.at(41);
                *no = Some(Box::new(this.expr()?));
            }
            Ok(())
        })
    }

    fn logic(&mut self, and: bool) -> Result<Tree, Stop> {
        let (rule, first_state, loop_state, again) = if and {
            (CONDITIONAL_AND, 53, 58, 60)
        } else {
            (CONDITIONAL_OR, 45, 50, 52)
        };
        let kind = if and { AND } else { OR };
        self.rule(rule, |this, node: &mut Tree, at| {
            this.base.at(first_state);
            *node = this.operand(and)?;
            let mut state = loop_state;
            while this.sync(state)? == kind {
                let op = this.take(first_state + 1, kind)?;
                if state == loop_state {
                    let first = Some(Box::new(std::mem::take(node)));
                    let shape = Shape::Logic {
                        and,
                        first,
                        ops: Vec::new(),
                        rest: Vec::new(),
                    };
                    *node = Tree { at, shape };
                }
                let Shape::Logic { ops, rest, .. } = &mut node.shape else {
                    return Ok(());
                };
                ops.push(op);
                this.base.at(first_state + 2);
                rest.push(Some(Box::new(this.operand(and)?)));
                state = again;
            }
            Ok(())
        })
    }

    fn operand(&mut self, and: bool) -> Result<Tree, Stop> {
        if and {
            self.relation(0)
        } else {
            self.logic(true)
        }
    }

    fn binary(
        &mut self,
        node: &mut Tree,
        at: usize,
        state: usize,
        accept: impl Fn(i32) -> bool,
    ) -> Result<(), Stop> {
        self.base.at(state);
        let op = self.base.expect_any(accept)?;
        let left = Some(Box::new(std::mem::take(node)));
        *node = Tree {
            at,
            shape: Shape::Binary {
                op,
                left,
                right: None,
            },
        };
        Ok(())
    }

    fn relation(&mut self, level: u8) -> Result<Tree, Stop> {
        self.recursive_rule(RELATION, Some(level), |this, node: &mut Tree, at| {
            this.base.at(62);
            *node = this.calc(0)?;
            let mut alt = this.predict(69, 3)?;
            while alt == 1 {
                this.binary(node, at, 65, |kind| {
                    (EQUALS..=GREATER).contains(&kind) || kind == IN
                })?;
                this.base.at(66);
                let right = this.relation(2)?;
                set_right(node, right);
                alt = this.predict(71, 3)?;
            }
            Ok(())
        })
    }

    fn calc(&mut self, level: u8) -> Result<Tree, Stop> {
        self.recursive_rule(CALC, Some(level), |this, node: &mut Tree, at| {
            this.base.at(73);
            *node = this.unary()?;
            let mut alt = this.predict(83, 5)?;
            while alt == 1 {
                if this.predict(81, 4)? == 1 {
                    this.binary(node, at, 76, |kind| matches!(kind, STAR | SLASH | PERCENT))?;
                    this.base.at(77);
                    let right = this.calc(3)?;
                    set_right(node, right);
                } else {
                    this.binary(node, at, 79, |kind| matches!(kind, PLUS | MINUS))?;
                    this.base.at(80);
                    let right = this.calc(2)?;
                    set_right(node, right);
                }
                alt = this.predict(85, 5)?;
            }
            Ok(())
        })
    }

    fn unary(&mut self) -> Result<Tree, Stop> {
        self.rule(UNARY, |this, node: &mut Tree, at| {
            *node = Tree {
                at,
                shape: Shape::Unary,
            };
            match this.predict(99, 8)? {
                1 => {
                    this.base.at(86);
                    *node = this.member()?;
                    Ok(())
                }
                2 => this.nots(node),
                _ => this.minuses(node),
            }
        })
    }

    fn nots(&mut self, node: &mut Tree) -> Parsed {
        node.shape = Shape::Prefix {
            not: true,
            ops: Vec::new(),
            member: None,
        };
        let Shape::Prefix { ops, member, .. } = &mut node.shape else {
            return Ok(());
        };
        self.sync(88)?;
        loop {
            ops.push(self.take(87, NOT)?);
            if self.sync(90)? != NOT {
                break;
            }
        }
        self.base.at(92);
        *member = Some(Box::new(self.member()?));
        Ok(())
    }

    fn minuses(&mut self, node: &mut Tree) -> Parsed {
        node.shape = Shape::Prefix {
            not: false,
            ops: Vec::new(),
            member: None,
        };
        let Shape::Prefix { ops, member, .. } = &mut node.shape else {
            return Ok(());
        };
        self.sync(94)?;
        loop {
            ops.push(self.take(93, MINUS)?);
            self.base.at(96);
            self.base.sync_only()?;
            if self.base.predict(7)? != 1 {
                break;
            }
        }
        self.base.at(98);
        *member = Some(Box::new(self.member()?));
        Ok(())
    }

    fn member(&mut self) -> Result<Tree, Stop> {
        self.recursive_rule(MEMBER, Some(0), |this, node: &mut Tree, at| {
            this.base.at(102);
            *node = this.primary()?;
            let mut alt = this.predict(128, 13)?;
            while alt == 1 {
                let shape = this.predict(126, 12)?;
                let member = Some(Box::new(std::mem::take(node)));
                node.at = at;
                match shape {
                    1 => this.select(member, node)?,
                    2 => this.member_call(member, node)?,
                    _ => this.index(member, node)?,
                }
                alt = this.predict(130, 13)?;
            }
            Ok(())
        })
    }

    fn select(&mut self, member: Child, node: &mut Tree) -> Parsed {
        node.shape = Shape::Select {
            member,
            op: None,
            optional: None,
            name: None,
        };
        let Shape::Select {
            op, optional, name, ..
        } = &mut node.shape
        else {
            return Ok(());
        };
        *op = Some(self.take(105, DOT)?);
        *optional = self.maybe((107, 106), QUESTION)?;
        self.base.at(109);
        *name = Some(self.escape_ident()?);
        Ok(())
    }

    fn member_call(&mut self, member: Child, node: &mut Tree) -> Parsed {
        node.shape = Shape::MemberCall {
            member,
            name: None,
            open: None,
            args: Vec::new(),
        };
        let Shape::MemberCall {
            name, open, args, ..
        } = &mut node.shape
        else {
            return Ok(());
        };
        self.take(111, DOT)?;
        *name = Some(self.take(112, IDENTIFIER)?);
        *open = Some(self.take(113, LEFT_PAREN)?);
        if starts(STARTS_EXPR, self.sync(115)?) {
            self.base.at(114);
            *args = self.expr_list()?;
        }
        self.take(117, RIGHT_PAREN)?;
        Ok(())
    }

    fn index(&mut self, member: Child, node: &mut Tree) -> Parsed {
        node.shape = Shape::Index {
            member,
            op: None,
            optional: None,
            index: None,
        };
        let Shape::Index {
            op,
            optional,
            index,
            ..
        } = &mut node.shape
        else {
            return Ok(());
        };
        *op = Some(self.take(119, LEFT_BRACKET)?);
        *optional = self.maybe((121, 120), QUESTION)?;
        self.base.at(123);
        *index = Some(Box::new(self.expr()?));
        self.take(124, RIGHT_BRACKET)?;
        Ok(())
    }

    fn primary(&mut self) -> Result<Tree, Stop> {
        self.rule(PRIMARY, |this, node: &mut Tree, at| {
            node.at = at;
            match this.predict(184, 25)? {
                1 => {
                    node.shape = Shape::Ident {
                        dot: None,
                        name: None,
                    };
                    let Shape::Ident { dot, name } = &mut node.shape else {
                        return Ok(());
                    };
                    *dot = this.maybe((132, 131), DOT)?;
                    *name = Some(this.take(134, IDENTIFIER)?);
                    Ok(())
                }
                2 => this.call(node),
                3 => {
                    this.take(144, LEFT_PAREN)?;
                    this.base.at(145);
                    *node = this.expr()?;
                    this.take(146, RIGHT_PAREN)?;
                    Ok(())
                }
                4 => this.list(node),
                5 => this.map(node),
                6 => this.message(node),
                _ => {
                    this.base.at(183);
                    *node = this.literal()?;
                    Ok(())
                }
            }
        })
    }

    fn call(&mut self, node: &mut Tree) -> Parsed {
        node.shape = Shape::Call {
            dot: None,
            name: None,
            open: None,
            args: Vec::new(),
        };
        let Shape::Call {
            dot,
            name,
            open,
            args,
        } = &mut node.shape
        else {
            return Ok(());
        };
        *dot = self.maybe((136, 135), DOT)?;
        *name = Some(self.take(138, IDENTIFIER)?);
        *open = Some(self.take(139, LEFT_PAREN)?);
        if starts(STARTS_EXPR, self.sync(141)?) {
            self.base.at(140);
            *args = self.expr_list()?;
        }
        self.take(143, RIGHT_PAREN)?;
        Ok(())
    }

    fn list(&mut self, node: &mut Tree) -> Parsed {
        node.shape = Shape::List {
            open: None,
            items: Vec::new(),
        };
        let Shape::List { open, items } = &mut node.shape else {
            return Ok(());
        };
        *open = Some(self.take(148, LEFT_BRACKET)?);
        if starts(STARTS_ITEM, self.sync(150)?) {
            self.base.at(149);
            *items = self.list_init()?;
        }
        self.maybe((153, 152), COMMA)?;
        self.take(155, RIGHT_BRACKET)?;
        Ok(())
    }

    fn map(&mut self, node: &mut Tree) -> Parsed {
        node.shape = Shape::Map {
            open: None,
            entries: Entries::default(),
        };
        let Shape::Map { open, entries } = &mut node.shape else {
            return Ok(());
        };
        *open = Some(self.take(156, LEFT_BRACE)?);
        if starts(STARTS_ITEM, self.sync(158)?) {
            self.base.at(157);
            *entries = self.map_entries()?;
        }
        self.maybe((161, 160), COMMA)?;
        self.take(163, RIGHT_BRACE)?;
        Ok(())
    }

    fn message(&mut self, node: &mut Tree) -> Parsed {
        let entries = Entries::default();
        node.shape = Shape::Message {
            dot: None,
            names: Vec::new(),
            open: None,
            entries,
        };
        let Shape::Message {
            dot,
            names,
            open,
            entries,
        } = &mut node.shape
        else {
            return Ok(());
        };
        *dot = self.maybe((165, 164), DOT)?;
        names.push(self.take(167, IDENTIFIER)?);
        let mut state = 172;
        while self.sync(state)? == DOT {
            self.take(168, DOT)?;
            names.push(self.take(169, IDENTIFIER)?);
            state = 174;
        }
        *open = Some(self.take(175, LEFT_BRACE)?);
        if starts(STARTS_FIELD, self.sync(177)?) {
            self.base.at(176);
            *entries = self.fields()?;
        }
        self.maybe((180, 179), COMMA)?;
        self.take(182, RIGHT_BRACE)?;
        Ok(())
    }

    fn expr_list(&mut self) -> Result<Vec<Child>, Stop> {
        self.rule(EXPR_LIST, |this, node: &mut Vec<Child>, _| {
            this.base.at(186);
            node.push(Some(Box::new(this.expr()?)));
            let mut state = 191;
            while this.sync(state)? == COMMA {
                this.take(187, COMMA)?;
                this.base.at(188);
                node.push(Some(Box::new(this.expr()?)));
                state = 193;
            }
            Ok(())
        })
    }

    fn list_init(&mut self) -> Result<Vec<Key>, Stop> {
        self.rule(LIST_INIT, |this, node: &mut Vec<Key>, _| {
            this.base.at(194);
            node.push(this.opt_expr()?);
            let mut state = 199;
            while this.predict(state, 27)? == 1 {
                this.take(195, COMMA)?;
                this.base.at(196);
                node.push(this.opt_expr()?);
                state = 201;
            }
            Ok(())
        })
    }

    fn fields(&mut self) -> Result<Entries, Stop> {
        self.rule(FIELDS, |this, node: &mut Entries, at| {
            node.at = at;
            this.base.at(202);
            node.keys.push(this.opt_field()?);
            node.colons.push(this.take(203, COLON)?);
            this.base.at(204);
            node.values.push(Some(Box::new(this.expr()?)));
            let mut state = 212;
            while this.predict(state, 28)? == 1 {
                this.take(205, COMMA)?;
                this.base.at(206);
                node.keys.push(this.opt_field()?);
                node.colons.push(this.take(207, COLON)?);
                this.base.at(208);
                node.values.push(Some(Box::new(this.expr()?)));
                state = 214;
            }
            Ok(())
        })
    }

    fn opt_field(&mut self) -> Result<Key, Stop> {
        self.rule(OPT_FIELD, |this, node: &mut Key, at| {
            node.at = at;
            node.optional = this.maybe((216, 215), QUESTION)?;
            this.base.at(218);
            node.name = this.escape_ident()?.1;
            Ok(())
        })
    }

    fn map_entries(&mut self) -> Result<Entries, Stop> {
        self.rule(MAP_ENTRIES, |this, node: &mut Entries, at| {
            node.at = at;
            this.base.at(220);
            node.keys.push(this.opt_expr()?);
            node.colons.push(this.take(221, COLON)?);
            this.base.at(222);
            node.values.push(Some(Box::new(this.expr()?)));
            let mut state = 230;
            while this.predict(state, 30)? == 1 {
                this.take(223, COMMA)?;
                this.base.at(224);
                node.keys.push(this.opt_expr()?);
                node.colons.push(this.take(225, COLON)?);
                this.base.at(226);
                node.values.push(Some(Box::new(this.expr()?)));
                state = 232;
            }
            Ok(())
        })
    }

    fn escape_ident(&mut self) -> Result<(usize, Name), Stop> {
        self.rule(ESCAPE_IDENT, |this, node: &mut (usize, Name), at| {
            node.0 = at;
            match this.sync(235)? {
                IDENTIFIER => node.1 = Name::Simple(this.take(233, IDENTIFIER)?),
                ESCAPED => node.1 = Name::Escaped(this.take(234, ESCAPED)?),
                _ => return Err(this.base.no_viable()),
            }
            Ok(())
        })
    }

    fn opt_expr(&mut self) -> Result<Key, Stop> {
        self.rule(OPT_EXPR, |this, node: &mut Key, at| {
            node.at = at;
            node.optional = this.maybe((238, 237), QUESTION)?;
            this.base.at(240);
            node.value = Some(Box::new(this.expr()?));
            Ok(())
        })
    }

    fn literal(&mut self) -> Result<Tree, Stop> {
        self.rule(LITERAL, |this, node: &mut Tree, at| {
            node.at = at;
            let alt = this.predict(256, 35)?;
            let sign = match alt {
                1 => this.maybe((243, 242), MINUS)?,
                3 => this.maybe((248, 247), MINUS)?,
                _ => None,
            };
            let value = match alt {
                1 => this.take(245, INT)?,
                2 => this.take(246, UINT)?,
                3 => this.take(250, FLOAT)?,
                4 => this.take(251, STRING)?,
                5 => this.take(252, BYTES)?,
                6 => this.take(253, TRUE)?,
                7 => this.take(254, FALSE)?,
                _ => this.take(255, NULL)?,
            };
            node.shape = Shape::Literal { sign, value };
            Ok(())
        })
    }
}

fn set_right(node: &mut Tree, tree: Tree) {
    if let Shape::Binary { right, .. } = &mut node.shape {
        *right = Some(Box::new(tree));
    }
}
