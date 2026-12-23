use super::embedded::{Shell, Step};
use super::text::Text;

pub(super) fn steps(source: &str) -> Vec<Step> {
    let mut found = Vec::new();
    let mut items: Vec<usize> = Vec::new();
    let mut lines = Lines { source, at: 0 }.peekable();
    let mut starts_block = true;
    while let Some((_, line)) = lines.next() {
        let mut text = line.trim_start_matches([' ', '\t']);
        let mut column = width(0, line, text);
        let is_blank = text.trim().is_empty();
        let interrupts = text.starts_with('#')
            || Fence::opened_by(line, text).is_some()
            || after_list_marker(text).is_some();
        if !is_blank && (starts_block || interrupts) {
            items.retain(|item| *item <= column);
        }
        starts_block = is_blank;
        while let Some(item) = after_list_marker(text) {
            column = width(column, text, item);
            text = item;
            items.push(column);
        }
        let item = items.last().copied().unwrap_or_default();
        let Some(fence) = Fence::opened_by(line, text).filter(|_| column < item + 4) else {
            continue;
        };
        starts_block = true;
        let mut script = Text::default();
        while let Some((at, line)) = lines.next_if(|(_, line)| {
            let text = line.trim_start_matches([' ', '\t']);
            text.trim().is_empty() || width(0, line, text) >= item
        }) {
            if fence.is_closed_by(line) {
                break;
            }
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
        let shell = first.filter(|line| line.starts_with("#!"));
        if shell.and_then(Shell::known).is_some() {
            found.push(Step::new(script, Vec::new(), None, Vec::new()));
        }
    }
    found
}

fn width(column: usize, line: &str, text: &str) -> usize {
    let before = line.get(..line.len() - text.len()).unwrap_or_default();
    before.chars().fold(column, |column, c| match c {
        '\t' => (column + 1).next_multiple_of(4),
        _ => column + 1,
    })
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
    fn opened_by(line: &str, text: &str) -> Option<Self> {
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

    fn texts(source: &str) -> Vec<String> {
        let steps = steps(source).into_iter();
        steps.map(|step| step.text).collect()
    }

    #[test]
    fn a_block_with_a_whole_script_is_checked() {
        let source = "# A\n```bash\n#!/bin/bash\na\n```\n\n- b\n\n  ~~~~\n  #!/usr/bin/env -S sh -e\n    c\n  ~~~\n  ~~~~\n";
        assert_eq!(
            texts(source),
            ["#!/bin/bash\na\n", "#!/usr/bin/env -S sh -e\n  c\n~~~\n",]
        );
    }

    #[test]
    fn an_open_block_ends_with_the_file() {
        assert_eq!(texts("```\r\n#! /bin/ksh\r\na"), ["#! /bin/ksh\na"]);
    }

    #[test]
    fn a_block_ends_with_its_list_item() {
        for source in [
            "1. A\n\n   ```sh\n   #!/bin/sh\n   a\n\nB\n\n```sh\n#!/bin/sh\nb\n```\n",
            "- A\n  - ```sh\n    #!/bin/sh\n    a\n\n```sh\n#!/bin/sh\nb\n```\n",
            "-\t```sh\n\t#!/bin/sh\n\ta\n\n- ```sh\n  #!/bin/sh\n  b\n",
        ] {
            assert_eq!(
                texts(source),
                ["#!/bin/sh\na\n\n", "#!/bin/sh\nb\n"],
                "{source}"
            );
        }
    }

    #[test]
    fn a_wrapped_line_stays_in_its_list_item() {
        for source in [
            "10. A\n`b` c\n\n    ```sh\n    #!/bin/sh\n    a\n    ```\n",
            "- A\n  - B\nc\n\n    ```sh\n    #!/bin/sh\n    a\n    ```\n",
        ] {
            assert_eq!(texts(source), ["#!/bin/sh\na\n"], "{source}");
        }
        assert_eq!(
            texts("- A\n# B\n    ```sh\n    #!/bin/sh\n    ```\n"),
            [""; 0]
        );
        let markers = format!("{}x\n#!\n", "- ".repeat(1 << 17));
        let started = std::time::Instant::now();
        assert_eq!(texts(&markers), [""; 0]);
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn examples_and_other_languages_are_left_out() {
        for source in [
            "```sh\n$ a <name>\n```\n",
            "```python\n#!/usr/bin/env python\n```\n",
            "```zsh\n#!/bin/zsh\n```\n",
            "#!/bin/sh\n",
            "A\n\n    ```sh\n    #!/bin/sh\n    ```\n",
            "```a``` #!/bin/sh\n#!/bin/sh\n",
            "````md\n```sh\n#!/bin/sh\n```\n````\n",
        ] {
            assert!(texts(source).is_empty(), "{source}");
        }
    }
}
