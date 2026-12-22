use super::{BodyKind, Checkpoint, LoopState, MOST_WASTED_PER_TOKEN, Parser};
use crate::ast::NodeId;
use crate::token::{TokenId, TokenKind};
use crate::{Error, Result};

pub(super) struct Kept {
    start: TokenId,
    end: TokenId,
    node: NodeId,
    functions_allowed: bool,
    body_kind: BodyKind,
    loop_state: LoopState,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Trial {
    Keep(bool),
    Discard(bool),
}

struct Level {
    questions: usize,
    angle: bool,
}

impl Parser {
    fn questions_before_colons(&self) -> Vec<bool> {
        let mut found = vec![false; self.scanned.tokens.len()];
        let mut questions: Vec<usize> = Vec::new();
        let mut levels = Vec::new();
        let mut level = Level {
            questions: 0,
            angle: false,
        };
        for (index, token) in self.scanned.tokens.iter().enumerate() {
            match token.kind {
                TokenKind::Question => questions.push(index),
                TokenKind::Colon => {
                    for question in questions.drain(level.questions..) {
                        found[question] = true;
                    }
                }
                TokenKind::Lt => level.angle = true,
                TokenKind::Comma if !level.angle => questions.truncate(level.questions),
                TokenKind::Semicolon => {
                    questions.truncate(level.questions);
                    level.angle = false;
                }
                TokenKind::OpenParen
                | TokenKind::OpenBracket
                | TokenKind::OpenBrace
                | TokenKind::InterpolationExpression => {
                    let inner = Level {
                        questions: questions.len(),
                        angle: false,
                    };
                    levels.push(std::mem::replace(&mut level, inner));
                }
                TokenKind::CloseParen | TokenKind::CloseBracket | TokenKind::CloseBrace => {
                    questions.truncate(level.questions);
                    if let Some(outer) = levels.pop() {
                        level = outer;
                    }
                }
                _ => {}
            }
        }
        found
    }

    pub(super) fn colon_may_follow(&mut self, question: TokenId) -> bool {
        if self.before_colon.is_empty() {
            self.before_colon = self.questions_before_colons();
        }
        self.before_colon
            .get(question.index())
            .copied()
            .unwrap_or(true)
    }

    fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            cursor: self.cursor,
            tokens: self.scanned.tokens.len(),
            changes: self.changes.len(),
            nodes: self.ast.nodes.len(),
            children: self.ast.children.len(),
            token_children: self.ast.token_children.len(),
            stack: self.stack.len(),
            functions_allowed: self.functions_allowed,
            body_kind: self.body_kind,
            loop_state: self.loop_state,
            depth: self.depth,
            steps: self.steps.get(),
            wasted: self.wasted,
            #[cfg(test)]
            reads: (self.reads.get(), self.wasted_reads),
        }
    }

    fn undo(&mut self, checkpoint: &Checkpoint) {
        while self.changes.len() > checkpoint.changes
            && let Some((id, token)) = self.changes.pop()
        {
            self.scanned.tokens[id.index()] = token;
        }
        self.scanned.tokens.truncate(checkpoint.tokens);
        self.scanned.groups.truncate(checkpoint.tokens);
        self.ast.nodes.truncate(checkpoint.nodes);
        self.ast.children.truncate(checkpoint.children);
        self.ast.token_children.truncate(checkpoint.token_children);
        self.kept
            .retain(|kept| kept.node.index() < checkpoint.nodes);
        self.wasted = checkpoint.wasted + self.steps.get() - checkpoint.steps;
        #[cfg(test)]
        {
            self.wasted_reads = checkpoint.reads.1 + self.reads.get() - checkpoint.reads.0;
        }
    }

    fn go_back(&mut self, checkpoint: &Checkpoint) {
        self.stack.truncate(checkpoint.stack);
        self.cursor = checkpoint.cursor;
        self.functions_allowed = checkpoint.functions_allowed;
        self.body_kind = checkpoint.body_kind;
        self.loop_state = checkpoint.loop_state;
        self.depth = checkpoint.depth;
    }

    fn try_out(&mut self, parse: impl FnOnce(&mut Self) -> Result<Trial>) -> Result<bool> {
        let checkpoint = self.checkpoint();
        let speculating = std::mem::replace(&mut self.speculating, true);
        let result = parse(self);
        self.speculating = speculating;
        if !matches!(result, Ok(Trial::Keep(_))) {
            self.undo(&checkpoint);
        }
        self.go_back(&checkpoint);
        if !speculating {
            self.changes.clear();
        }
        if self.wasted > MOST_WASTED_PER_TOKEN * self.scanned_tokens as u64 {
            return self.unsupported(self.cursor, "the code can be read in too many ways");
        }
        match result {
            Ok(Trial::Keep(outcome) | Trial::Discard(outcome)) => Ok(outcome),
            Err(error @ (Error::Unsupported { .. } | Error::TimedOut)) => Err(error),
            Err(_) => Ok(false),
        }
    }

    pub(super) fn remembered(
        &mut self,
        token: TokenId,
        parse: impl FnOnce(&mut Self) -> Result<Trial>,
    ) -> Result<bool> {
        if let Some(&known) = self.outcomes.get(&token) {
            return Ok(known);
        }
        let outcome = self.try_out(parse)?;
        if token.index() < self.scanned_tokens {
            _ = self.outcomes.insert(token, outcome);
        }
        Ok(outcome)
    }

    pub(super) fn trial_expression(&mut self) -> Result<Kept> {
        let start = self.cursor;
        let node = self.expression_without_cascade()?;
        Ok(Kept {
            start,
            end: self.cursor,
            node,
            functions_allowed: self.functions_allowed,
            body_kind: self.body_kind,
            loop_state: self.loop_state,
        })
    }

    pub(super) fn take_kept(&mut self, cascades: bool) -> Option<NodeId> {
        let here = self.token(self.cursor).offset;
        while let Some(kept) = self.kept.last() {
            let start = self.token(kept.start).offset;
            if start > here {
                return None;
            }
            let kept = self.kept.pop()?;
            let cascade_follows = matches!(
                self.kind_of(kept.end),
                TokenKind::PeriodPeriod | TokenKind::QuestionPeriodPeriod
            );
            if kept.start == self.cursor
                && kept.functions_allowed == self.functions_allowed
                && kept.body_kind == self.body_kind
                && kept.loop_state == self.loop_state
                && !(cascades && cascade_follows)
            {
                self.cursor = kept.end;
                return Some(kept.node);
            }
        }
        None
    }
}
