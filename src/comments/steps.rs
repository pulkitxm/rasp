use std::sync::LazyLock;

use regex::Regex;

use super::{Comment, lex};
use crate::lang::Lang;

static KEY: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"^( *(?:- +)*)(["']?[\w.-]+["']?) *:(?: +(.*))?$"#).ok());
static BLOCK: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new("(?:^|[ :-] *)[|>][-+0-9]{0,2}(?: +#.*)?$").ok());
static EXPRESSION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?s)\$\{\{.*?\}\}").ok());

struct Line<'a> {
    start: usize,
    text: &'a str,
}

impl Line<'_> {
    fn indent(&self) -> Option<usize> {
        let indent = self.text.len() - self.text.trim_start_matches(' ').len();
        (!self.text.trim().is_empty()).then_some(indent)
    }

    fn key(&self) -> Option<(usize, &str, &str)> {
        let found = KEY.as_ref()?.captures(self.text.trim_end())?;
        let name = found.get(2)?.as_str().trim_matches(['"', '\'']);
        let value = found.get(3).map_or("", |value| value.as_str());
        Some((found.get(1)?.len(), name, value))
    }

    fn opens_a_block(&self) -> bool {
        BLOCK
            .as_ref()
            .is_some_and(|block| block.is_match(self.text.trim_end()))
    }
}

pub(super) fn is_in(path: &str, text: &str) -> bool {
    let path = path.replace('\\', "/");
    let name = path.rsplit('/').next().unwrap_or(&path);
    let is_workflow = [".github", ".gitea", ".forgejo"].iter().any(|host| {
        let folder = format!("{host}/workflows/");
        path.starts_with(&folder) || path.contains(&format!("/{folder}"))
    });
    is_workflow
        || (matches!(name, "action.yml" | "action.yaml")
            && text.lines().any(|line| line.starts_with("runs:")))
}

fn lines(text: &str) -> Vec<Line<'_>> {
    let mut at = 0;
    text.split_inclusive('\n')
        .map(|line| {
            let start = at;
            at += line.len();
            Line { start, text: line }
        })
        .collect()
}

fn block_end(lines: &[Line<'_>], opener: usize, column: usize) -> usize {
    let inside = lines.iter().skip(opener + 1);
    let length = inside
        .take_while(|line| line.indent().is_none_or(|indent| indent > column))
        .count();
    opener + 1 + length
}

struct Block {
    opener: usize,
    end: usize,
}

fn blocks(lines: &[Line<'_>]) -> Vec<Block> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let is_comment = line.text.trim_start().starts_with('#');
        if is_comment || !line.opens_a_block() {
            at += 1;
            continue;
        }
        let dashes = || line.text.len() - line.text.trim_start_matches([' ', '-']).len();
        let column = line
            .key()
            .map_or_else(|| dashes().saturating_sub(2), |(column, ..)| column);
        let end = block_end(lines, at, column);
        found.push(Block { opener: at, end });
        at = end;
    }
    found
}

fn beside<'a>(
    lines: &'a [Line<'_>],
    blocks: &[Block],
    (at, column): (usize, usize),
    wanted: &str,
) -> Option<&'a str> {
    let is_quoted = |at: usize| {
        let is_inside = |block: &Block| block.opener < at && at < block.end;
        blocks.iter().any(is_inside)
    };
    let starts = |line: &Line<'_>| {
        line.key().is_some_and(|(found, ..)| found == column)
            && line.indent().is_some_and(|indent| indent < column)
    };
    let value = |at: usize| {
        let (found, name, value) = lines.get(at)?.key()?;
        (found == column && name == wanted).then(|| value.trim_matches(['"', '\'']))
    };
    let mut up = at;
    loop {
        if !is_quoted(up) {
            if let Some(value) = value(up) {
                return Some(value);
            }
            let line = lines.get(up)?;
            let is_above = line.indent().is_some_and(|indent| indent < column);
            if starts(line) || (is_above && !line.text.trim_start().starts_with('#')) {
                break;
            }
        }
        up = up.checked_sub(1)?;
    }
    for (below, line) in lines.iter().enumerate().skip(at + 1) {
        if is_quoted(below) || line.text.trim_start().starts_with('#') {
            continue;
        }
        if line.indent().is_some_and(|indent| indent < column) {
            return None;
        }
        if let Some(value) = value(below) {
            return Some(value);
        }
    }
    None
}

fn lang_of_a_shell(shell: &str) -> Option<Lang> {
    let program = shell.split_whitespace().next().unwrap_or("");
    let program = program.rsplit('/').next().unwrap_or(program);
    match program {
        "bash" | "sh" | "zsh" | "dash" => Some(Lang::Shell),
        "pwsh" | "powershell" => Some(Lang::PowerShell),
        "node" | "bun" | "deno" => Some(Lang::JavaScript),
        "ruby" => Some(Lang::Ruby),
        _ => program.starts_with("python").then_some(Lang::Python),
    }
}

fn lang_of(lines: &[Line<'_>], blocks: &[Block], block: &Block) -> Option<Lang> {
    let (column, name, _) = lines.get(block.opener)?.key()?;
    match name {
        "run" => beside(lines, blocks, (block.opener, column), "shell")
            .map_or(Some(Lang::Shell), lang_of_a_shell),
        "script" => {
            let above = lines.get(..block.opener)?.iter().enumerate().rev();
            let (with, inputs) = above
                .filter(|(_, line)| !line.text.trim_start().starts_with('#'))
                .find(|(_, line)| line.indent().is_some_and(|indent| indent < column))?;
            let (column, name, _) = inputs.key()?;
            if name != "with" {
                return None;
            }
            let action = beside(lines, blocks, (with, column), "uses")?;
            let is_script = action.contains("github-script");
            Some(if is_script {
                Lang::JavaScript
            } else {
                Lang::Shell
            })
        }
        _ => None,
    }
}

fn without_expressions(text: &str) -> String {
    let Some(expression) = EXPRESSION.as_ref() else {
        return text.to_owned();
    };
    let hidden = |found: &regex::Captures<'_>| {
        let found = found.get(0).map_or("", |found| found.as_str());
        found
            .bytes()
            .map(|byte| if byte == b'\n' { '\n' } else { 'x' })
            .collect::<String>()
    };
    expression.replace_all(text, hidden).into_owned()
}

fn inside(text: &str, lines: &[Line<'_>], lang: Lang) -> Vec<Comment> {
    let indent = lines.iter().filter_map(Line::indent).min().unwrap_or(0);
    let mut code = String::new();
    let mut starts = Vec::new();
    for line in lines {
        let cut = if line.indent().is_some() { indent } else { 0 };
        starts.push((code.len(), line.start + cut));
        let cut_off = line.text.get(cut..).unwrap_or("");
        let words = cut_off.trim_end_matches(['\n', '\r']);
        code.push_str(words);
        if words.len() < cut_off.len() {
            code.push('\n');
        }
    }
    let code = without_expressions(&code);
    let real = |at: usize| {
        let line = starts.partition_point(|(start, _)| *start <= at);
        let (start, real) = starts
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or((0, 0));
        real + at - start
    };
    lex(&code, lang)
        .every_comment()
        .filter_map(|comment| {
            let (start, last) = (real(comment.start), real(comment.end.checked_sub(1)?));
            let body = text.get(start..=last)?.to_owned();
            Some(Comment {
                start,
                end: last + 1,
                body,
            })
        })
        .collect()
}

pub(super) fn comments(text: &str) -> Vec<Comment> {
    let lines = lines(text);
    let blocks = blocks(&lines);
    blocks
        .iter()
        .filter_map(|block| {
            let lang = lang_of(&lines, &blocks, block)?;
            let content = lines.get(block.opener + 1..block.end)?;
            Some(inside(text, content, lang))
        })
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{comments, is_in};

    fn bodies(text: &str) -> Vec<String> {
        let found = comments(text).into_iter();
        found.map(|comment| comment.body).collect()
    }

    #[test]
    fn a_step_is_read_in_its_own_language() {
        for (text, expected) in [
            (
                "- run: |\n    # a\n    b '#c' # d\n  name: e\n",
                &["# a", "# d"][..],
            ),
            ("- run: |\n    '''# a\n  shell: python\n", &[]),
            (
                "- shell: python\n  run: |\n    a = '''\n    # b\n    ''' # c\n",
                &["# c"],
            ),
            ("- shell: cmd\n  run: |\n    # a\n", &[]),
            ("- shell: pwsh\n  run: |\n    <# a #>\n", &["<# a #>"]),
            (
                "- uses: actions/github-script@v7\n  with:\n    script: |\n      // a\n      b('//c') /* d */\n",
                &["// a", "/* d */"],
            ),
            (
                "- with:\n    script: |\n      // a\n  uses: actions/github-script@v7\n",
                &["// a"],
            ),
            (
                "- uses: a/ssh@v1\n  with:\n    script: |\n      # a\n      // b\n",
                &["# a"],
            ),
            (
                "- run: |\n    cat <<EOF\n    # a\n    EOF\n    # b\n",
                &["# b"],
            ),
            ("- run: |\n    echo ${{ a == '# b' }} # c\n", &["# c"]),
            (
                "- run: |\n    cat > a.yml <<'EOF'\n    - run: |\n        # a\n    EOF\n- run: >-\n    # b\n",
                &["# b"],
            ),
            (
                "- name: |\n    # a\n- env:\n    script: |\n      # b\n",
                &[],
            ),
        ] {
            assert_eq!(bodies(text), expected, "{text}");
        }
    }

    #[test]
    fn a_comment_keeps_its_place() {
        let text = "a:\n  - run: |\n\n      b\n        c # \u{e9} d\r\n      /* e */\n";
        let found = comments(text);
        assert_eq!(found.len(), 1);
        assert_eq!(text.get(found[0].start..found[0].end), Some("# \u{e9} d"));
    }

    #[test]
    fn only_workflows_and_actions_have_steps() {
        assert!(is_in(".github/workflows/a.yml", ""));
        assert!(is_in("a/.github/workflows/b.yaml", ""));
        assert!(is_in(
            "a/action.yml",
            "name: a\nruns:\n  using: composite\n"
        ));
        assert!(!is_in("a/action.yml", "name: a\n"));
        assert!(!is_in("a/b.yml", "runs:\n"));
    }
}
