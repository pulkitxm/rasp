use super::super::super::flow::has_braces;
use super::{Posix, has_pattern, target_span};
use crate::ast::{Assign, Command, FuncDecl, Redirect, Word, WordPart};
use crate::token::Token;

fn literal_part(part: &WordPart, out: &mut String) {
    match part {
        WordPart::Lit(lit) if has_braces(&lit.value) => {}
        WordPart::Lit(lit) => {
            out.extend(lit.value.chars().filter(|c| !matches!(c, '\\' | '*' | '?')));
        }
        WordPart::Single(single) => out.push_str(&single.value),
        WordPart::Double(double) => {
            for part in &double.parts {
                literal_part(part, out);
            }
        }
        _ => {}
    }
}

fn literal_text(word: &Word) -> String {
    let mut out = String::new();
    for part in &word.parts {
        literal_part(part, &mut out);
    }
    out
}

fn is_pattern(word: &Word) -> bool {
    word.parts.iter().any(|part| match part {
        WordPart::Lit(lit) => has_pattern(&lit.value),
        WordPart::Glob(_) => true,
        _ => false,
    })
}

impl Posix<'_, '_, '_> {
    pub(super) fn assignment(&mut self, assign: &Assign) {
        if assign.append {
            self.all(
                3024,
                target_span(assign, self.tree.src),
                "POSIX sh has no `+=` for variables.",
            );
        }
        if let Some(array) = &assign.array {
            let span = (
                array.lparen.offset() as usize,
                array.rparen.offset() as usize + 1,
            );
            self.all(3030, span, "POSIX sh has no arrays.");
        }
    }

    pub(super) fn redirect(&mut self, redir: &Redirect) {
        let start = redir.pos().offset() as usize;
        let op = redir.op_pos.offset() as usize;
        let stop = redir.word.end().offset() as usize;
        if let Some(fd) = &redir.fd {
            if fd.value.starts_with('{') {
                if fd.value.contains('[') {
                    return;
                }
                self.all(3022, (start, stop), "POSIX sh has no `{name}` descriptors.");
            } else if fd.value.len() > 1 {
                self.all(3023, (start, stop), "POSIX sh has descriptors 0 to 9 only.");
            }
        }
        match redir.op {
            Token::WordHdoc => {
                self.all(3011, (op, op + 3), "POSIX sh has no here strings.");
                return;
            }
            Token::Hdoc | Token::DashHdoc => return,
            Token::RdrAll => {
                self.not_busybox(3020, (op, stop), "POSIX sh has no `&>`. Use `>file 2>&1`.");
            }
            Token::DplOut if redir.fd.is_none() => self.both_streams(redir, (op, stop)),
            _ => {}
        }
        let (from, target) = match redir.op {
            Token::RdrAll | Token::AppAll => (op + 1, literal_text(&redir.word)),
            _ => (op, literal_text(&redir.word)),
        };
        if target.contains("/dev/tcp") || target.contains("/dev/udp") {
            self.all(3025, (from, stop), "POSIX sh has no network redirections.");
        }
        if is_pattern(&redir.word) {
            self.all(
                3031,
                (from, stop),
                "POSIX sh does not expand patterns in a redirection.",
            );
        }
    }

    fn both_streams(&mut self, redir: &Redirect, span: (usize, usize)) {
        let start = redir.word.pos().offset() as usize;
        let raw = self.text(start, span.1);
        let target = literal_text(&redir.word);
        if raw.starts_with(|c: char| c == '-' || c.is_ascii_digit())
            || target.chars().all(|c| c.is_ascii_digit())
        {
            return;
        }
        self.all(3021, span, "POSIX sh has no `>&file`. Use `>file 2>&1`.");
    }

    pub(super) fn function(&mut self, func: &FuncDecl, start: usize) {
        let stop = self.function_end(func);
        if func.rsrv_word {
            let code = if func.parens { 2112 } else { 2113 };
            self.lint.span(
                code,
                super::Severity::Warning,
                (start, stop),
                "The `function` keyword is not standard. Write `name() { ..; }`.",
            );
        }
        if func.names.iter().any(|name| {
            name.value.starts_with(|c: char| c.is_ascii_digit())
                || !name
                    .value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
        }) {
            self.all(
                3033,
                (start, stop),
                "POSIX sh allows only letters, digits and `_` in function names.",
            );
        }
    }

    fn function_end(&self, func: &FuncDecl) -> usize {
        let mut body = &func.body;
        while let Some(Command::Binary(binary)) = &body.cmd {
            body = &binary.x;
        }
        let stop = body
            .cmd
            .as_ref()
            .map_or_else(|| body.end(), Command::end)
            .offset() as usize;
        self.after_spaces(stop)
    }

    pub(super) fn after_spaces(&self, mut stop: usize) -> usize {
        let rest = self.tree.src.get(stop..).unwrap_or_default();
        let after = rest.trim_start_matches([' ', '\t']);
        stop += rest.len() - after.len();
        if after.starts_with('#') {
            stop += after.find('\n').unwrap_or(after.len());
        }
        stop
    }
}
