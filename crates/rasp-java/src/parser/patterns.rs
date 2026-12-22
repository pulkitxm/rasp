use super::tag::Tag;
use super::{Parse, Parser};
use crate::ast::{Data, Id, Variable};
use crate::token::Keyword;

impl Parser<'_, '_> {
    pub fn instance_target(&mut self) -> Parse<Id> {
        if self.skip_pattern(self.at).is_some() || self.tag() == Tag::Key(Keyword::Final) {
            return self.outer_pattern();
        }
        self.parse_type()
    }

    fn outer_pattern(&mut self) -> Parse<Id> {
        let mut at = self.at;
        while self.tag_at(at) == Tag::Key(Keyword::Final) || self.tag_at(at) == Tag::At {
            at = self.skip_annotations(at).unwrap_or(at) + usize::from(self.tag_at(at) != Tag::At);
        }
        if self.word_at(at, "var") && self.tag_at(at + 1).is_name() {
            return self.fail_at(self.tok(at).start, "'var' is not allowed here");
        }
        self.nested(Self::pattern)
    }

    pub fn pattern(&mut self) -> Parse<Id> {
        let start = self.start();
        if self.eat(Tag::Underscore) {
            return Ok(self.node(start, Data::AnyPattern));
        }
        let modifiers = self.modifiers()?;
        self.require_only_final(modifiers)?;
        let first = self.start();
        let (ty, is_var) = self.variable_type()?;
        if self.tag() == Tag::LeftParen
            && let Some(deconstructor) = ty
        {
            if !self.modifiers_are_empty(modifiers) {
                return self.fail_at(start, "modifiers are not allowed on record patterns");
            }
            return self.record_pattern(deconstructor);
        }
        let name = self.variable_name()?;
        let variable = self.node(
            start.min(first),
            Data::Variable(Box::new(Variable {
                modifiers,
                name,
                ty,
                is_var,
                receiver_name: None,
                init: None,
                enum_constant: false,
                doc: None,
            })),
        );
        Ok(self.node(start, Data::BindingPattern { variable }))
    }

    fn record_pattern(&mut self, deconstructor: Id) -> Parse<Id> {
        self.expect(Tag::LeftParen)?;
        let mut patterns = Vec::new();
        if self.tag() != Tag::RightParen {
            loop {
                patterns.push(self.nested(Self::pattern)?);
                if !self.eat(Tag::Comma) {
                    break;
                }
            }
        }
        self.expect(Tag::RightParen)?;
        let start = self.start_of(deconstructor);
        Ok(self.node(
            start,
            Data::DeconstructionPattern {
                deconstructor,
                patterns,
            },
        ))
    }

    fn starts_case_pattern(&self) -> bool {
        self.skip_pattern(self.at)
            .is_some_and(|end| !self.has_generic_array(self.at..end))
    }

    fn has_generic_array(&self, range: std::ops::Range<usize>) -> bool {
        range.clone().any(|at| {
            self.tag_at(at).closing_angles() > 0 && self.tag_at(at + 1) == Tag::LeftBracket
        }) && self.angles_close_before_brackets(range)
    }

    fn angles_close_before_brackets(&self, range: std::ops::Range<usize>) -> bool {
        let mut depth = 0_usize;
        for at in range {
            let tag = self.tag_at(at);
            if tag == Tag::LESS {
                depth += 1;
            }
            let closing = tag.closing_angles();
            depth = depth.saturating_sub(closing);
            if closing > 0 && depth == 0 && self.tag_at(at + 1) == Tag::LeftBracket {
                return true;
            }
        }
        false
    }

    pub fn case_label(&mut self) -> Parse<Id> {
        let start = self.start();
        if self.starts_case_pattern() {
            let pattern = self.outer_pattern()?;
            return Ok(self.node(start, Data::PatternCaseLabel { pattern }));
        }
        let expr = self.with_lambdas_refused(true, Self::expression)?;
        Ok(self.node(start, Data::ConstantCaseLabel { expr }))
    }
}
