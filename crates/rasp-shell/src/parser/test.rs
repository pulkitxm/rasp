use super::{BASH_ZSH, Parser, fail, follow_err_exp, quote, show};
use crate::ast::{BinaryTest, Command, ParenTest, Stmt, TestClause, TestExpr, UnaryTest, WordPart};
use crate::error::{Res, quoted};
use crate::token::Token;

fn unary_op(val: &str) -> Option<Token> {
    Some(match val {
        "!" => Token::ExclMark,
        "-e" | "-a" => Token::TsExists,
        "-f" => Token::TsRegFile,
        "-d" => Token::TsDirect,
        "-c" => Token::TsCharSp,
        "-b" => Token::TsBlckSp,
        "-p" => Token::TsNmPipe,
        "-S" => Token::TsSocket,
        "-L" | "-h" => Token::TsSmbLink,
        "-k" => Token::TsSticky,
        "-g" => Token::TsGIDSet,
        "-u" => Token::TsUIDSet,
        "-G" => Token::TsGrpOwn,
        "-O" => Token::TsUsrOwn,
        "-N" => Token::TsModif,
        "-r" => Token::TsRead,
        "-w" => Token::TsWrite,
        "-x" => Token::TsExec,
        "-s" => Token::TsNoEmpty,
        "-t" => Token::TsFdTerm,
        "-z" => Token::TsEmpStr,
        "-n" => Token::TsNempStr,
        "-o" => Token::TsOptSet,
        "-v" => Token::TsVarSet,
        "-R" => Token::TsRefVar,
        _ => return None,
    })
}

fn written_op(text: &str) -> Option<Token> {
    match text {
        "<" | "<=" => Some(Token::RdrIn),
        ">" | ">=" => Some(Token::RdrOut),
        text => binary_op(text),
    }
}

fn binary_op(val: &str) -> Option<Token> {
    Some(match val {
        "=" => Token::Assgn,
        "==" => Token::Equal,
        "!=" => Token::Nequal,
        "=~" => Token::TsReMatch,
        "-nt" => Token::TsNewer,
        "-ot" => Token::TsOlder,
        "-ef" => Token::TsDevIno,
        "-eq" => Token::TsEql,
        "-ne" => Token::TsNeq,
        "-le" => Token::TsLeq,
        "-ge" => Token::TsGeq,
        "-lt" => Token::TsLss,
        "-gt" => Token::TsGtr,
        _ => return None,
    })
}

impl Parser<'_> {
    fn closes_test(&self) -> bool {
        self.val == "]]" || (self.loose && self.val == "]")
    }

    fn test_op(&self) -> Option<Token> {
        let val = if self.loose {
            self.val.trim_start_matches('\\')
        } else {
            &self.val
        };
        match val {
            "-a" if self.loose => Some(Token::AndAnd),
            "-o" if self.loose => Some(Token::OrOr),
            "<" | "<=" if self.loose => Some(Token::RdrIn),
            ">" | ">=" if self.loose => Some(Token::RdrOut),
            val if self.loose
                && val.strip_prefix('-').is_some_and(|name| {
                    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic())
                }) =>
            {
                binary_op(val).or(Some(Token::TsNewer))
            }
            val => binary_op(val),
        }
    }

    pub(super) fn test_clause(&mut self, stmt: &mut Stmt) -> Res<()> {
        let left = self.pos;
        let old = self.pre_nested(quote::TEST_EXPR);
        self.next()?;
        let Some(x) = self.test_binary(false)? else {
            return Err(follow_err_exp(left, "[["));
        };
        stmt.comments.append(&mut self.acc_coms);
        let right = if self.loose && self.is_word("]") {
            let right = self.pos;
            self.next()?;
            right
        } else {
            self.matched_rsrv(left, Token::DblLeftBrack, Token::DblRightBrack)?
        };
        self.post_nested(old);
        stmt.cmd = Some(Command::Test(Box::new(TestClause { left, right, x })));
        Ok(())
    }

    fn test_binary(&mut self, past_and_or: bool) -> Res<Option<TestExpr>> {
        _ = self.got(Token::Newl)?;
        let left = if past_and_or {
            self.test_unary()?
        } else {
            self.enter_node()?;
            self.test_binary(true)?
        };
        let whole = left.map_or(Ok(None), |left| self.test_operation(left).map(Some));
        if !past_and_or {
            self.leave_node();
        }
        whole
    }

    fn test_operation(&mut self, x: TestExpr) -> Res<TestExpr> {
        _ = self.got(Token::Newl)?;
        let op = match self.tok {
            Token::AndAnd | Token::OrOr | Token::RdrIn | Token::RdrOut => self.tok,
            Token::DblQuote | Token::SglQuote if self.loose => return self.quoted_test(x),
            Token::Eof | Token::RightParen => return Ok(x),
            Token::LitWord if self.closes_test() => return Ok(x),
            Token::LitWord => self.test_op().ok_or_else(|| {
                self.cur_err(format!("not a valid test operator: {}", quoted(&self.val)))
            })?,
            Token::Lit => {
                return Err(self.cur_err("test operator words must consist of a single literal"));
            }
            tok => {
                return Err(self.cur_err(format!("not a valid test operator: {}", show(tok))));
            }
        };
        let op_pos = self.pos;
        let y = if matches!(op, Token::AndAnd | Token::OrOr) {
            self.next()?;
            self.test_binary(false)?
                .ok_or_else(|| follow_err_exp(op_pos, op.text()))?
        } else {
            if op == Token::TsReMatch {
                self.check_lang(op_pos, BASH_ZSH, "regex tests")?;
                self.rx_open_parens = 0;
                self.quote = quote::TEST_EXPR_REGEXP;
            }
            if !matches!(x, TestExpr::Word(_)) {
                return Err(fail(
                    op_pos,
                    "expected `&&`, `||` or `]]` after complex expr",
                ));
            }
            self.next()?;
            TestExpr::Word(self.follow_word(op, op_pos)?)
        };
        Ok(TestExpr::Binary(Box::new(BinaryTest { op, x, y })))
    }

    fn quoted_test(&mut self, x: TestExpr) -> Res<TestExpr> {
        let op_pos = self.pos;
        let sign = self.get_word()?.unwrap_or_default();
        let op = match sign.parts.as_slice() {
            [WordPart::Single(single)] => written_op(&single.value),
            [WordPart::Double(double)] => match double.parts.as_slice() {
                [WordPart::Lit(lit)] => written_op(&lit.value),
                _ => None,
            },
            _ => None,
        };
        let op = op.ok_or_else(|| fail(op_pos, "not a valid test operator"))?;
        let y = TestExpr::Word(self.follow_word(op, op_pos)?);
        Ok(TestExpr::Binary(Box::new(BinaryTest { op, x, y })))
    }

    fn test_unary(&mut self) -> Res<Option<TestExpr>> {
        let op_pos = self.pos;
        let op = match self.tok {
            Token::Eof | Token::RightParen => return Ok(None),
            Token::LitWord => unary_op(&self.val).filter(|op| {
                self.lang.is_bash() || !matches!(op, Token::TsRefVar | Token::TsModif)
            }),
            Token::ExclMark => Some(Token::ExclMark),
            _ => None,
        };
        if let Some(op) = op {
            self.next()?;
            let x = if op == Token::ExclMark {
                self.test_binary(false)?
                    .ok_or_else(|| follow_err_exp(op_pos, op.text()))?
            } else {
                TestExpr::Word(self.follow_word(op, op_pos)?)
            };
            return Ok(Some(TestExpr::Unary(Box::new(UnaryTest { op_pos, op, x }))));
        }
        if self.tok == Token::LeftParen {
            self.next()?;
            let Some(x) = self.test_binary(false)? else {
                return Err(follow_err_exp(op_pos, "("));
            };
            let rparen = self.matched(op_pos, Token::LeftParen, Token::RightParen)?;
            return Ok(Some(TestExpr::Paren(Box::new(ParenTest {
                lparen: op_pos,
                rparen,
                x,
            }))));
        }
        if self.tok == Token::LitWord && self.closes_test() {
            return Ok(None);
        }
        Ok(self.get_word()?.map(TestExpr::Word))
    }
}
