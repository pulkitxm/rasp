use super::embedded::{Step, known};
use super::text::Text;

pub(super) fn steps(source: &str) -> Vec<Step> {
    let mut found = Vec::new();
    let mut lines = Lines { source, at: 0 };
    while let Some((_, line)) = lines.next() {
        let Some(fence) = Fence::opened_by(line) else {
            continue;
        };
        let mut script = Text::default();
        for (at, line) in lines
            .by_ref()
            .take_while(|(_, line)| !fence.is_closed_by(line))
        {
            let spaces = line.len() - line.trim_start_matches([' ', '\t']).len();
            let cut = spaces.min(fence.indent);
            let text = line.get(cut..).unwrap_or_default();
            if let Some(text) = text.strip_suffix("\r\n") {
                script.push(text, at + cut);
                script.push("\n", at + line.len() - 1);
            } else {
                script.push(text, at + cut);
            }
        }
        let first = script.value.lines().next();
        let shell = first.filter(|line| line.starts_with("#!")).and_then(known);
        if let Some((shell, _)) = shell {
            found.push(Step::new(script, Vec::new(), (shell, ""), Vec::new()));
        }
    }
    found
}

struct Lines<'a> {
    source: &'a str,
    at: usize,
}

impl<'a> Iterator for Lines<'a> {
    type Item = (usize, &'a str);

    fn next(&mut self) -> Option<Self::Item> {
        let line = self.source.get(self.at..)?.split_inclusive('\n').next()?;
        let at = self.at;
        self.at += line.len();
        Some((at, line))
    }
}

fn after_list_marker(text: &str) -> Option<&str> {
    let digits = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let marks = if digits.len() == text.len() {
        ['-', '*', '+'].as_slice()
    } else {
        &['.', ')']
    };
    let item = digits.strip_prefix(marks)?;
    let text = item.trim_start_matches([' ', '\t']);
    (text.len() < item.len()).then_some(text)
}

struct Fence {
    mark: char,
    length: usize,
    indent: usize,
}

impl Fence {
    fn opened_by(line: &str) -> Option<Self> {
        let mut text = line.trim_start_matches([' ', '\t']);
        while let Some(item) = after_list_marker(text) {
            text = item;
        }
        let mark = text
            .chars()
            .next()
            .filter(|mark| matches!(mark, '`' | '~'))?;
        let info = text.trim_start_matches(mark);
        let length = text.len() - info.len();
        (length >= 3 && !(mark == '`' && info.contains('`'))).then_some(Self {
            mark,
            length,
            indent: line.len() - text.len(),
        })
    }

    fn is_closed_by(&self, line: &str) -> bool {
        let text = line.trim();
        text.len() >= self.length && text.trim_start_matches(self.mark).is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::steps;

    fn texts(source: &str) -> Vec<(&'static str, String)> {
        let steps = steps(source).into_iter();
        steps.map(|step| (step.shell, step.text)).collect()
    }

    #[test]
    fn a_block_with_a_whole_script_is_checked() {
        let source = "# A\n```bash\n#!/bin/bash\na\n```\n\n- b\n\n  ~~~~\n  #!/usr/bin/env -S sh -e\n    c\n  ~~~\n  ~~~~\n";
        assert_eq!(
            texts(source),
            [
                ("bash", "#!/bin/bash\na\n".to_owned()),
                ("sh", "#!/usr/bin/env -S sh -e\n  c\n~~~\n".to_owned()),
            ]
        );
    }

    #[test]
    fn an_open_block_ends_with_the_file() {
        assert_eq!(
            texts("```\r\n#! /bin/ksh\r\na"),
            [("ksh", "#! /bin/ksh\na".to_owned())]
        );
    }

    #[test]
    fn examples_and_other_languages_are_left_out() {
        for source in [
            "```sh\n$ a <name>\n```\n",
            "```python\n#!/usr/bin/env python\n```\n",
            "```zsh\n#!/bin/zsh\n```\n",
            "#!/bin/sh\n",
            "```a``` #!/bin/sh\n#!/bin/sh\n",
            "````md\n```sh\n#!/bin/sh\n```\n````\n",
        ] {
            assert!(texts(source).is_empty(), "{source}");
        }
    }
}
