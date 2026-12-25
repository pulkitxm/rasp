/*! Objective-C declarations, ported from `clang/lib/Format/UnwrappedLineParser.cpp` of LLVM
23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::kinds::{Kind, ObjC, TT};

use super::UnwrappedLineParser;

impl UnwrappedLineParser<'_, '_> {
    fn parse_objc_method(&mut self) {
        loop {
            if self.format_tok.is(Kind::Semi) {
                self.next_token();
                self.add_unwrapped_line();
                return;
            }
            if self.format_tok.is(Kind::LBrace) {
                if self.style.brace_wrapping.after_function {
                    self.add_unwrapped_line();
                }
                self.parse_plain_block();
                self.add_unwrapped_line();
                return;
            }
            self.next_token();
            if self.eof() {
                return;
            }
        }
    }

    fn parse_objc_protocol_list(&mut self) {
        loop {
            self.next_token();
            if self
                .format_tok
                .is_one_of((Kind::Semi, Kind::LBrace, ObjC::End))
            {
                return;
            }
            if self.eof() || self.format_tok.is(Kind::Greater) {
                break;
            }
        }
        self.next_token();
    }

    fn parse_objc_until_at_end(&mut self) {
        loop {
            if self.format_tok.is(ObjC::End) {
                self.next_token();
                self.add_unwrapped_line();
                return;
            }
            if self.format_tok.is(Kind::LBrace) {
                self.parse_plain_block();
                self.add_unwrapped_line();
            } else if self.format_tok.is(Kind::RBrace) {
                self.next_token();
                self.add_unwrapped_line();
            } else if self.format_tok.is_one_of((Kind::Minus, Kind::Plus)) {
                self.next_token();
                if self.format_tok.is_one_of((Kind::LParen, Kind::Identifier)) {
                    self.parse_objc_method();
                }
            } else {
                let start = self.format_tok;
                self.parse_statement();
                if self.format_tok.same(start) && !self.eof() {
                    self.next_token();
                    self.add_unwrapped_line();
                }
            }
            if self.eof() {
                return;
            }
        }
    }

    pub(super) fn parse_objc_interface_or_implementation(&mut self) {
        self.next_token();
        self.next_token();

        if self.format_tok.is(Kind::Less) {
            self.parse_objc_lightweight_generics();
        }
        if self.format_tok.is(Kind::Colon) {
            self.next_token();
            self.next_token();
            if self.format_tok.is(Kind::Less) {
                self.parse_objc_lightweight_generics();
            }
        } else if self.format_tok.is(Kind::LParen) {
            self.parse_parens(TT::Unknown, false);
        }

        if self.format_tok.is(Kind::Less) {
            self.parse_objc_protocol_list();
        }

        if self.format_tok.is(Kind::LBrace) {
            if self.style.brace_wrapping.after_objc_declaration {
                self.add_unwrapped_line();
            }
            self.parse_block(true, 1, true, true, None, false);
        }

        self.add_unwrapped_line();

        self.parse_objc_until_at_end();
    }

    fn parse_objc_lightweight_generics(&mut self) {
        let mut open_angles = 1u32;
        loop {
            self.next_token();
            if self
                .format_tok
                .is_one_of((Kind::Semi, Kind::LBrace, ObjC::End))
            {
                break;
            }
            if self.format_tok.is(Kind::Less) {
                open_angles += 1;
            } else if self.format_tok.is(Kind::Greater) {
                open_angles -= 1;
            }
            if self.eof() || open_angles == 0 {
                break;
            }
        }
        self.next_token();
    }

    pub(super) fn parse_objc_protocol(&mut self) -> bool {
        self.next_token();

        if self.format_tok.is(Kind::LParen) {
            return false;
        }

        self.next_token();

        if self.format_tok.is(Kind::Less) {
            self.parse_objc_protocol_list();
        }

        if self.format_tok.is(Kind::Semi) {
            self.next_token();
            self.add_unwrapped_line();
            return true;
        }

        self.add_unwrapped_line();
        self.parse_objc_until_at_end();
        true
    }
}
