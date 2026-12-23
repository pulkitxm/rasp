use rasp_shell::Finding;

pub(super) struct SafeFixes<'a> {
    text: &'a str,
    early: bool,
    translated: bool,
    end: usize,
}

impl<'a> SafeFixes<'a> {
    pub(super) fn new(text: &'a str, ksh: bool) -> Self {
        Self {
            text,
            early: ksh || reads_substitutions_early(text),
            translated: text.lines().any(has_translated_text),
            end: end_of_commands(text),
        }
    }

    pub(super) fn allows(&self, finding: &Finding) -> bool {
        let before = self.text.get(..finding.start).unwrap_or_default();
        let after = self.text.get(finding.end..).unwrap_or_default();
        let Some(fixed) = self.text.get(finding.start..finding.end) else {
            return false;
        };
        if finding.fix.is_empty()
            || self.translated
            || finding.end > self.end
            || ends_with_dollar(before)
        {
            return false;
        }
        match finding.code {
            2250 => stays_one_variable(fixed, after),
            2006 => !self.early && moves_out_of_backquotes(fixed),
            _ => false,
        }
    }
}

fn reads_substitutions_early(text: &str) -> bool {
    let mut head = text
        .lines()
        .take_while(|line| line.is_empty() || line.starts_with(['#', '\u{feff}']));
    head.any(|line| line.contains("ksh"))
        || text.contains("alias")
        || text.contains("BASH_ALIASES")
        || text.lines().any(reads_another_file)
}

fn ends_with_dollar(before: &str) -> bool {
    let mut before = before;
    while let Some(rest) = before
        .strip_suffix("\\\n")
        .or_else(|| before.strip_suffix("\\\r\n"))
    {
        before = rest;
    }
    before.ends_with('$')
}

fn stays_one_variable(variable: &str, after: &str) -> bool {
    let joins = |c: char| c.is_alphanumeric() || c == '_';
    variable.is_ascii()
        && !variable.contains('\\')
        && !after.starts_with(['{', ',', '}', '['])
        && !after.starts_with("\\\n")
        && !after.starts_with("\\\r")
        && !after
            .strip_prefix(['"', ':'])
            .is_some_and(|after| after.starts_with(joins))
}

fn reads_another_file(line: &str) -> bool {
    let starts = |c: char| c.is_whitespace() || ";&|()`\"'\\{!".contains(c);
    let sources = |(at, _): (usize, &str)| {
        let before = line.get(..at).unwrap_or_default();
        let after = line.get(at + 1..).unwrap_or_default();
        let file = after.trim_start_matches(['"', '\'']);
        let operand = file.trim_start();
        (before.is_empty() || before.ends_with(starts))
            && !before.trim_end().ends_with("find")
            && (file.starts_with(['\\', '<', '>'])
                || operand.len() < file.len() && !operand.is_empty())
            && !operand.starts_with([';', '&', '|', ')'])
    };
    !line.trim_start().starts_with('#')
        && (line.match_indices('.').any(sources)
            || line
                .split(|c| starts(c) || matches!(c, '<' | '>'))
                .any(|word| word == "source"))
}

fn pairs_match(text: &str, start: char, stop: char) -> bool {
    let mut open = 0_usize;
    for c in text.chars() {
        match c {
            _ if c == start => open += 1,
            _ if c == stop && open == 0 => return false,
            _ if c == stop => open -= 1,
            _ => {}
        }
    }
    open == 0
}

fn has_translated_text(line: &str) -> bool {
    let (mut quoted, mut unescaped, mut escaped) = (false, false, false);
    let mut last = ' ';
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let starts = last.is_whitespace() || "=(\"'`;&|<>".contains(last);
        if c == '$' && !escaped && chars.peek() == Some(&'"') {
            if starts || !quoted || !unescaped {
                return true;
            }
        } else if c == '"' {
            quoted = !quoted;
            unescaped ^= !escaped;
        }
        escaped = c == '\\' && !escaped;
        last = c;
    }
    false
}

fn is_redirect(word: &str) -> bool {
    word.trim_start_matches(|c: char| c.is_ascii_digit())
        .starts_with(['<', '>'])
        && !word.contains([';', '|', '(', '`'])
        && !word.contains("&&")
        && !word.ends_with('&')
}

fn leaves(line: &str) -> bool {
    let ends = |rest: &str| {
        !rest.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '=' | '-'))
    };
    if line.strip_prefix("exit").is_some_and(ends) {
        return true;
    }
    let Some(rest) = line.strip_prefix("exec").filter(|rest| ends(rest)) else {
        return false;
    };
    let mut joined = false;
    let redirects = rest.split_whitespace().all(|word| {
        let file = joined && !word.contains([';', '|', '&', '<', '>', '(', '`']);
        joined = !joined && is_redirect(word) && word.ends_with(['<', '>']);
        file || is_redirect(word)
    });
    !redirects || rest.trim().is_empty()
}

fn end_of_commands(text: &str) -> usize {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        at += line.len();
        if leaves(line) {
            break;
        }
    }
    at
}

const KEYWORDS: [&str; 22] = [
    "case",
    "coproc",
    "do",
    "done",
    "elif",
    "else",
    "end",
    "esac",
    "fi",
    "for",
    "foreach",
    "function",
    "if",
    "in",
    "repeat",
    "select",
    "then",
    "time",
    "until",
    "while",
    "always",
    "nocorrect",
];

fn changes_case(text: &str) -> bool {
    let mut open = Vec::new();
    let mut parameters = 0_usize;
    let mut last = ' ';
    for c in text.chars() {
        match c {
            '{' => {
                open.push(last == '$');
                parameters += usize::from(last == '$');
            }
            '}' => parameters -= usize::from(open.pop() == Some(true)),
            '^' | ',' | '~' if parameters > 0 => return true,
            _ => {}
        }
        last = c;
    }
    false
}

fn has_a_bare_brace(text: &str) -> bool {
    let mut bare = text.split('\'').step_by(2);
    bare.any(|text| text.contains("{ "))
}

fn has_a_number_as_file(text: &str) -> bool {
    let mut operator = false;
    let mut number = false;
    for c in text.chars() {
        let redirects = matches!(c, '<' | '>');
        if redirects && number || operator && c == '{' {
            return true;
        }
        number = c.is_ascii_digit() && (operator || number);
        operator = redirects || c == '|' || c == '&';
    }
    false
}

fn moves_out_of_backquotes(text: &str) -> bool {
    let Some(inner) = text
        .strip_prefix('`')
        .and_then(|text| text.strip_suffix('`'))
    else {
        return false;
    };
    let mut words = inner.split(|c: char| !c.is_alphanumeric() && c != '_');
    let special = ["|&", "LINENO", "<<", "\n", "[[", "! !", "\\", "#"];
    let parses = |script: &str| rasp_shell::same_script(script, script);
    if inner.replace("$(", "").contains('(')
        || special.iter().any(|text| inner.contains(text))
        || changes_case(inner)
        || has_a_bare_brace(inner)
        || has_a_number_as_file(inner)
        || words.any(|word| KEYWORDS.contains(&word))
    {
        return false;
    }
    pairs_match(inner, '{', '}')
        && pairs_match(inner, '[', ']')
        && parses(inner)
        && rasp_shell::same_script(text, &format!("$({inner})"))
}
