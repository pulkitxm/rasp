const STATEMENTS: [&str; 20] = [
    "alter", "analyze", "begin", "comment", "commit", "create", "delete", "drop", "explain",
    "grant", "insert", "merge", "replace", "revoke", "rollback", "select", "truncate", "update",
    "values", "with",
];
const SPECIAL: &[u8] = br"\$#[{@";
const SEVERAL_MEANINGS: [&str; 5] = ["/*!", "/*m!", "'''", "\"\"\"", "stdin"];

pub(super) fn never_closed(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    is_plain(&text) && unclosed(&text) == Some(true)
}

fn is_plain(text: &str) -> bool {
    !text.bytes().any(|byte| SPECIAL.contains(&byte))
        && !SEVERAL_MEANINGS.iter().any(|part| text.contains(part))
        && !text
            .match_indices("//")
            .any(|(at, _)| text.get(..at).is_some_and(|before| !before.ends_with(':')))
        && !text.lines().any(|line| matches!(line.trim(), "/" | "go"))
        && !after_word(text, "q").any(|rest| rest.starts_with('\''))
        && !after_word(text, "nq").any(|rest| rest.starts_with('\''))
        && after_word(text, "format").all(|rest| rest.trim_start().starts_with('('))
}

fn is_name(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn after_word<'a>(text: &'a str, word: &'a str) -> impl Iterator<Item = &'a str> {
    text.match_indices(word).filter_map(move |(at, _)| {
        let rest = text.get(at + word.len()..)?;
        let whole = !text.get(..at)?.ends_with(is_name) && !rest.starts_with(is_name);
        whole.then_some(rest)
    })
}

fn unclosed(text: &str) -> Option<bool> {
    let mut depth = 0_usize;
    let mut starts = true;
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let length = match first {
            '\'' | '"' | '`' => quoted(rest, first)?,
            '-' if rest.starts_with("--") => line_comment(rest)?,
            '/' if rest.starts_with("/*") => comment(rest)?,
            letter if letter.is_whitespace() => letter.len_utf8(),
            letter if starts && letter != ';' => {
                let word = rest.split(|letter| !is_name(letter)).next()?;
                starts = false;
                STATEMENTS.contains(&word).then_some(word.len())?
            }
            other => {
                match other {
                    ';' => starts = true,
                    '(' => depth += 1,
                    ')' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                other.len_utf8()
            }
        };
        rest = rest.get(length..)?;
    }
    Some(depth > 0)
}

fn quoted(rest: &str, quote: char) -> Option<usize> {
    let mut at = 1;
    loop {
        at += rest.get(at..)?.find(quote)? + 1;
        if !rest.get(at..)?.starts_with(quote) {
            return Some(at);
        }
        at += 1;
    }
}

fn line_comment(rest: &str) -> Option<usize> {
    let line = rest.lines().next().unwrap_or(rest);
    let after = line.get(2..).unwrap_or_default();
    let is_arithmetic = !after.is_empty() && !after.starts_with(char::is_whitespace);
    (!is_arithmetic || !line.contains(')')).then_some(line.len())
}

fn comment(rest: &str) -> Option<usize> {
    let body = rest.get(2..)?;
    let end = body.find("*/")?;
    (!body.get(..end)?.contains("/*")).then_some(end + 4)
}

#[cfg(test)]
mod tests {
    use super::never_closed;

    #[test]
    fn plain_sql_with_an_open_bracket_counts() {
        for text in [
            "select from where ((;",
            "SELECT a FROM b WHERE (c = 1;\nSELECT ')';",
            "select (a -- )\n;",
            "select (a /* ) */;",
            "select \u{e9}t\u{e9}, (",
            "-- a note (see below)\ncreate table s (id bigint default nextval('users_id_seq'), a text;",
            "create table s (\n  prompt text,\n  format (a),\n  a int;\nselect 1;",
        ] {
            assert!(never_closed(text), "{text}");
        }
    }

    #[test]
    fn closed_brackets_and_everything_with_two_meanings_do_not_count() {
        for text in [
            "",
            "select (a);",
            "select '(', \"(\", 'it''s (';",
            "select 1 -- note (\n;",
            "select 1 /* note ( */;",
            "create rule r as on insert to t do also (select 1; select 2);",
            "select 'it\\'s (';",
            "# note (\nselect 1;",
            "// note (\nselect 1;",
            "select [odd ( name] from t;",
            "select `(`, 'http://a.b/(';",
            "select $body$ ( $body$;",
            "select abs(5--3);",
            "select (5--3);\nselect (1;",
            "/* outer /* inner */ still ( here */ select 1;",
            "select (1 /*! + 1) */;",
            "select '''it's (a''' as x;",
            ".print a list (first\nselect 1;",
            "PROMPT a list (first\nselect 1;",
            "select 1;\nPAUSE press Enter (or stop\nselect 1;",
            "begin a; end;\n/\nSHOW a (",
            "select 1\nGO\nselect (",
            ":setvar a (\nselect 1;",
            "\\echo (\nselect 1;",
            "copy t (a) from stdin;\n:(\n",
            "select q'!it's (!' from dual;",
            "select nq'!it's (!' from dual;",
            "insert into t format csv\n1,:(\n",
            "{ note one ( } select 1;",
            "* note (first\nselect 1;",
            "select a) from b;",
            "select ('",
            "select ( /*",
        ] {
            assert!(!never_closed(text), "{text}");
        }
    }
}
