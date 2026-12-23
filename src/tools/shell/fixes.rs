use rasp_shell::Finding;

pub(super) struct SafeFixes<'a> {
    text: &'a str,
    early: bool,
    translated: bool,
    end: usize,
}

impl<'a> SafeFixes<'a> {
    pub(super) fn new(path: &str, text: &'a str) -> Self {
        Self {
            text,
            early: reads_substitutions_early(path, text),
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

fn reads_substitutions_early(path: &str, text: &str) -> bool {
    let mut head = text
        .lines()
        .take_while(|line| line.is_empty() || line.starts_with(['#', '\u{feff}']));
    path.ends_with("ksh")
        || head.any(|line| line.contains("ksh"))
        || text.contains("alias")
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
            && (file.starts_with('\\') || operand.len() < file.len() && !operand.is_empty())
            && !operand.starts_with([';', '&', '|', ')'])
    };
    !line.trim_start().starts_with('#')
        && (line.match_indices('.').any(sources) || line.split(starts).any(|word| word == "source"))
}

fn braces_match(text: &str) -> bool {
    let mut open = 0_usize;
    for c in text.chars() {
        match c {
            '{' => open += 1,
            '}' if open == 0 => return false,
            '}' => open -= 1,
            _ => {}
        }
    }
    open == 0
}

fn has_translated_text(line: &str) -> bool {
    line.match_indices("$\"").any(|(at, _)| {
        let before = line.get(..at).unwrap_or_default();
        let opens = |c: char| c.is_whitespace() || "=(\"'`;&|<>".contains(c);
        before.is_empty() || before.ends_with(opens) || before.matches('"').count() % 2 == 0
    })
}

fn end_of_commands(text: &str) -> usize {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let leaves = ["exit", "exec"].iter().any(|word| {
            line.strip_prefix(word)
                .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
        });
        at += line.len();
        if leaves {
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

fn moves_out_of_backquotes(text: &str) -> bool {
    let Some(inner) = text
        .strip_prefix('`')
        .and_then(|text| text.strip_suffix('`'))
    else {
        return false;
    };
    let mut words = inner.split(|c: char| !c.is_alphanumeric() && c != '_');
    let special = ["|&", "LINENO", "<<", "\n", "[[", "! !", "\\", "#", "`"];
    let changes_case = inner.contains("${") && inner.contains(['^', ',', '~']);
    if inner.replace("$(", "").contains('(')
        || special.iter().any(|text| inner.contains(text))
        || changes_case
        || words.any(|word| KEYWORDS.contains(&word))
    {
        return false;
    }
    braces_match(inner)
        && rasp_shell::same_script(inner, inner)
        && rasp_shell::same_script(text, &format!("$({inner})"))
}
