use std::rc::Rc;

use crate::ast::{
    ArithmExpr, ArrayExpr, Assign, Command, File, IfClause, Loop, ParamExp, Redirect, SglQuoted,
    Stmt, TestExpr, Word, WordPart,
};
use crate::lexer::valid_name;
use crate::token::Token;

pub(crate) fn simplify(file: &mut File) {
    stmts(&mut file.stmts);
}

fn stmts(list: &mut [Stmt]) {
    for one in list {
        stmt(one);
    }
}

fn stmt(stmt: &mut Stmt) {
    if let Some(cmd) = &mut stmt.cmd {
        command(cmd);
    }
    for redir in &mut stmt.redirs {
        redirect(redir);
    }
}

fn redirect(redir: &mut Redirect) {
    word(&mut redir.word);
    if let Some(body) = redir
        .hdoc
        .as_mut()
        .and_then(Rc::get_mut)
        .and_then(|body| body.get_mut())
        .and_then(|body| body.word.as_mut())
    {
        word(body);
    }
}

fn words<'a>(list: impl IntoIterator<Item = &'a mut Word>) {
    for one in list {
        word(one);
    }
}

fn assigns(list: &mut [Assign]) {
    for assign in list {
        if let Some(index) = &mut assign.index {
            arithm(index, true);
        }
        words(&mut assign.value);
        if let Some(value) = &mut assign.array {
            array(value);
        }
    }
}

fn array(array: &mut ArrayExpr) {
    for elem in &mut array.elems {
        if let Some(index) = &mut elem.index {
            arithm(index, true);
        }
        words(&mut elem.value);
    }
}

fn if_clause(cmd: &mut IfClause) {
    stmts(&mut cmd.cond);
    stmts(&mut cmd.then);
    if let Some(els) = &mut cmd.els {
        if_clause(els);
    }
}

fn command(cmd: &mut Command) {
    match cmd {
        Command::Call(cmd) => {
            assigns(&mut cmd.assigns);
            words(&mut cmd.args);
        }
        Command::If(cmd) => if_clause(cmd),
        Command::While(cmd) => {
            stmts(&mut cmd.cond);
            stmts(&mut cmd.body.stmts);
        }
        Command::For(cmd) => {
            match &mut cmd.header {
                Loop::Words(iter) => words(&mut iter.items),
                Loop::CStyle(header) => {
                    for expr in [&mut header.init, &mut header.cond, &mut header.post]
                        .into_iter()
                        .flatten()
                    {
                        arithm(expr, false);
                    }
                }
            }
            stmts(&mut cmd.body.stmts);
        }
        Command::Repeat(cmd) => {
            word(&mut cmd.count);
            stmts(&mut cmd.body.stmts);
        }
        Command::Case(cmd) => {
            word(&mut cmd.word);
            for item in &mut cmd.items {
                words(&mut item.patterns);
                stmts(&mut item.stmts);
            }
        }
        Command::Block(cmd) => stmts(&mut cmd.stmts),
        Command::Try(cmd) => {
            stmts(&mut cmd.body.stmts);
            stmts(&mut cmd.always.stmts);
        }
        Command::Subshell(cmd) => {
            if !cmd.may_be_arithmetic() {
                inline_subshell(&mut cmd.stmts);
            }
            stmts(&mut cmd.stmts);
        }
        Command::Binary(cmd) => {
            stmt(&mut cmd.x);
            stmt(&mut cmd.y);
        }
        Command::Func(cmd) => {
            stmt(&mut cmd.body);
            words(&mut cmd.args);
        }
        Command::Arithm(cmd) => root(&mut cmd.x),
        Command::Test(cmd) => {
            test_root(&mut cmd.x);
            test(&mut cmd.x);
        }
        Command::Decl(cmd) => {
            assigns(&mut cmd.assigns);
            assigns(&mut cmd.args);
        }
        Command::Let(cmd) => {
            for expr in &mut cmd.exprs {
                arithm(expr, false);
            }
        }
        Command::Time(cmd) => {
            if let Some(timed) = &mut cmd.stmt {
                stmt(timed);
            }
        }
        Command::Coproc(cmd) => {
            words(&mut cmd.name);
            stmt(&mut cmd.stmt);
        }
        Command::TestDecl(cmd) => {
            word(&mut cmd.description);
            stmt(&mut cmd.body);
        }
    }
}

fn inline_subshell(list: &mut Vec<Stmt>) {
    loop {
        let [inner] = list.as_mut_slice() else {
            return;
        };
        if inner.negated
            || inner.background
            || inner.coprocess
            || inner.disown
            || !inner.redirs.is_empty()
        {
            return;
        }
        let Some(Command::Subshell(sub)) = &mut inner.cmd else {
            return;
        };
        if sub.may_be_arithmetic() || !inner.comments.is_empty() || !sub.last.is_empty() {
            return;
        }
        let nested = std::mem::take(&mut sub.stmts);
        *list = nested;
    }
}

fn word(word: &mut Word) {
    single_quotes(&mut word.parts);
    parts(&mut word.parts);
}

fn parts(list: &mut [WordPart]) {
    for part in list {
        match part {
            WordPart::Lit(_) | WordPart::Single(_) | WordPart::Glob(_) => {}
            WordPart::Double(part) => parts(&mut part.parts),
            WordPart::Param(part) => param(part),
            WordPart::Cmd(part) => {
                inline_subshell(&mut part.stmts);
                stmts(&mut part.stmts);
            }
            WordPart::Arithm(part) => root(&mut part.x),
            WordPart::Proc(part) => stmts(&mut part.stmts),
        }
    }
}

fn unescaped(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut escaped = false;
    for c in text.chars() {
        match c {
            '\\' => {
                escaped = !escaped;
                if escaped {
                    continue;
                }
            }
            '\'' => return None,
            '$' | '"' | '`' => escaped = false,
            _ if escaped => return None,
            _ => {}
        }
        out.push(c);
    }
    Some(out)
}

fn single_quotes(parts: &mut [WordPart]) {
    for part in parts {
        let WordPart::Double(quoted) = part else {
            return;
        };
        let [WordPart::Lit(lit)] = quoted.parts.as_slice() else {
            return;
        };
        let Some(value) = unescaped(&lit.value).filter(|_| !quoted.dollar) else {
            continue;
        };
        if value == lit.value {
            return;
        }
        *part = WordPart::Single(SglQuoted {
            left: quoted.left,
            right: quoted.right.add_col(1),
            dollar: false,
            value: value.into(),
        });
    }
}

fn param(param: &mut ParamExp) {
    if let Some(slice) = &mut param.slice {
        for expr in [&mut slice.offset, &mut slice.length].into_iter().flatten() {
            remove_parens(expr);
            inline_param(expr);
        }
    }
    if let Some(nested) = &mut param.nested {
        parts(std::slice::from_mut(nested));
    }
    for index in param.index.iter_mut().chain(&mut param.subscripts) {
        arithm(index, true);
    }
    if let Some(slice) = &mut param.slice {
        for expr in [&mut slice.offset, &mut slice.length].into_iter().flatten() {
            arithm(expr, false);
        }
    }
    if let Some(replace) = &mut param.repl {
        words(&mut replace.orig);
        words(&mut replace.with);
    }
    if let Some(exp) = &mut param.exp {
        words(&mut exp.word);
    }
}

fn take(expr: &mut ArithmExpr) -> ArithmExpr {
    std::mem::replace(expr, ArithmExpr::Word(Word::default()))
}

fn remove_parens(expr: &mut ArithmExpr) {
    while let ArithmExpr::Paren(paren) = expr {
        *expr = take(&mut paren.x);
    }
}

fn inline_param(expr: &mut ArithmExpr) {
    let ArithmExpr::Word(word) = expr else {
        return;
    };
    let [WordPart::Param(param)] = word.parts.as_mut_slice() else {
        return;
    };
    if !param.simple() {
        return;
    }
    if let Some(name) = param.param.take_if(|name| valid_name(&name.value)) {
        word.parts = vec![WordPart::Lit(name)];
    }
}

fn root(expr: &mut ArithmExpr) {
    remove_parens(expr);
    inline_param(expr);
    arithm(expr, false);
}

fn arithm(expr: &mut ArithmExpr, in_index: bool) {
    match expr {
        ArithmExpr::Word(one) => word(one),
        ArithmExpr::Binary(expr) => {
            if !in_index {
                inline_param(&mut expr.x);
                inline_param(&mut expr.y);
            }
            arithm(&mut expr.x, in_index);
            arithm(&mut expr.y, in_index);
        }
        ArithmExpr::Unary(expr) => arithm(&mut expr.x, in_index),
        ArithmExpr::Paren(expr) => {
            if !in_index {
                remove_parens(&mut expr.x);
                inline_param(&mut expr.x);
            }
            arithm(&mut expr.x, in_index);
        }
        ArithmExpr::Flags(expr) => words(&mut expr.x),
        ArithmExpr::Call(expr) => {
            for arg in &mut expr.args {
                arithm(arg, true);
            }
        }
    }
}

fn take_test(expr: &mut TestExpr) -> TestExpr {
    std::mem::replace(expr, TestExpr::Word(Word::default()))
}

fn test_root(expr: &mut TestExpr) {
    while let TestExpr::Paren(paren) = expr {
        *expr = take_test(&mut paren.x);
    }
    merge_negation(expr);
}

fn unquote_param(expr: &mut TestExpr) {
    let TestExpr::Word(word) = expr else {
        return;
    };
    let [WordPart::Double(quoted)] = word.parts.as_mut_slice() else {
        return;
    };
    if matches!(quoted.parts.as_slice(), [WordPart::Param(_)]) {
        word.parts = std::mem::take(&mut quoted.parts);
    }
}

fn merge_negation(expr: &mut TestExpr) {
    let TestExpr::Unary(not) = expr else {
        return;
    };
    if not.op != Token::ExclMark {
        return;
    }
    match &mut not.x {
        TestExpr::Unary(inner) => {
            inner.op = match inner.op {
                Token::TsEmpStr => Token::TsNempStr,
                Token::TsNempStr => Token::TsEmpStr,
                Token::ExclMark => {
                    *expr = take_test(&mut inner.x);
                    return;
                }
                _ => return,
            };
        }
        TestExpr::Binary(inner) => {
            inner.op = match inner.op {
                Token::Equal => Token::Nequal,
                Token::Nequal => Token::Equal,
                _ => return,
            };
        }
        _ => return,
    }
    *expr = take_test(&mut not.x);
}

fn test(expr: &mut TestExpr) {
    match expr {
        TestExpr::Word(one) => word(one),
        TestExpr::Binary(expr) => {
            unquote_param(&mut expr.x);
            merge_negation(&mut expr.x);
            if expr.op == Token::Assgn {
                expr.op = Token::Equal;
            }
            if !matches!(expr.op, Token::Equal | Token::Nequal | Token::TsReMatch) {
                unquote_param(&mut expr.y);
            }
            merge_negation(&mut expr.y);
            test(&mut expr.x);
            test(&mut expr.y);
        }
        TestExpr::Unary(expr) => {
            unquote_param(&mut expr.x);
            test(&mut expr.x);
        }
        TestExpr::Paren(expr) => {
            test_root(&mut expr.x);
            test(&mut expr.x);
        }
    }
}
