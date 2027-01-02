const CONTROL_WORDS: [&str; 9] = [
    "if", "else", "end", "range", "with", "define", "block", "#", "/",
];

pub(super) fn is_control_comment(comment: &str) -> bool {
    let text = comment.trim_start_matches('#').trim_start();
    if text.starts_with("{%") || text.starts_with("<%") {
        return true;
    }
    text.strip_prefix("{{").is_some_and(|inside| {
        let inside = inside.trim_start_matches(['-', '~', ' ']);
        CONTROL_WORDS.iter().any(|word| {
            inside.strip_prefix(word).is_some_and(|rest| {
                !word.ends_with(char::is_alphabetic)
                    || !rest.starts_with(|next: char| next.is_alphanumeric() || "_.".contains(next))
            })
        })
    })
}

pub(super) fn has_mark_outside_texts(source: &str) -> bool {
    if !["{{", "{%", "<%"].iter().any(|mark| source.contains(mark)) {
        return false;
    }
    let mut scan = Scan::default();
    source.lines().any(|line| scan.line(line))
}

#[derive(Default)]
struct Scan {
    quote: Option<u8>,
    block: Option<usize>,
    depth: usize,
}

impl Scan {
    fn line(&mut self, line: &str) -> bool {
        let indent = line.len() - line.trim_start_matches(' ').len();
        if let Some(parent) = self.block {
            if indent > parent || line.trim().is_empty() {
                return false;
            }
            self.block = None;
        }
        let bytes = line.as_bytes();
        let is_space = |at: usize| bytes.get(at).is_none_or(u8::is_ascii_whitespace);
        let mut at = indent;
        let mut is_start = true;
        let mut first = indent;
        while let Some(&byte) = bytes.get(at) {
            let rest = bytes.get(at..).unwrap_or_default();
            if let Some(quote) = self.quote {
                let is_pair = if quote == b'"' {
                    byte == b'\\'
                } else {
                    rest.starts_with(b"''")
                };
                if byte == quote && !is_pair {
                    self.quote = None;
                }
                at += if is_pair { 2 } else { 1 };
                continue;
            }
            if byte == b'#' && (at == 0 || is_space(at - 1)) {
                return line.get(at..).is_some_and(is_control_comment);
            }
            if rest.starts_with(b"{%") || rest.starts_with(b"<%") {
                return true;
            }
            if let Some(inside) = rest.strip_prefix(b"{{") {
                let end = memchr::memmem::find(inside, b"}}").unwrap_or(inside.len());
                let inside = inside.get(..end).unwrap_or_default();
                let is_expression = at > 0 && bytes.get(at - 1) == Some(&b'$');
                let breaks = |mark: &&[u8]| memchr::memmem::find(inside, mark).is_some();
                if !is_expression && (is_start || [&b": "[..], b" #"].iter().any(breaks)) {
                    return true;
                }
                at += 2 + end + 2;
                is_start = false;
                continue;
            }
            let is_mark = is_space(at + 1) && matches!(byte, b'-' | b':' | b'?');
            if is_start && matches!(byte, b'"' | b'\'') {
                self.quote = Some(byte);
                is_start = false;
            } else if is_start && matches!(byte, b'|' | b'>') && self.depth == 0 {
                self.block = Some(first);
                return false;
            } else if (is_start || self.depth > 0) && matches!(byte, b'[' | b'{') {
                self.depth += 1;
                is_start = true;
            } else if self.depth > 0 && matches!(byte, b']' | b'}') {
                self.depth -= 1;
                is_start = false;
            } else if is_start && matches!(byte, b'!' | b'&') {
                while !is_space(at + 1) {
                    at += 1;
                }
            } else if is_mark && (is_start || byte == b':') || self.depth > 0 && byte == b',' {
                if byte == b'-' && is_start {
                    first = first.max(at);
                    let next = (at + 1..bytes.len()).find(|next| !is_space(*next));
                    if let Some(next) = next
                        && !matches!(bytes.get(next), Some(b'|' | b'>'))
                    {
                        first = next;
                    }
                }
                is_start = true;
            } else if !byte.is_ascii_whitespace() {
                is_start = false;
            }
            at += 1;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::has_mark_outside_texts;

    #[test]
    fn a_mark_in_a_text_or_a_comment_makes_no_template() {
        for text in [
            "run: echo ${{ inputs.name }}\n",
            "run: ${{ inputs.name }}\n",
            "on: ${{ 'a: b' }}\n",
            "name: \"{{ item }}\"\n",
            "name: 'it''s {{ item }}'\n",
            "name: \"a \\\" {{ item }}\"\n",
            "name: \"a\n  {{ item }}\"\n",
            "- \"{{ item }}\"\n- a: [\"{{ b }}\", '{% c %}']\n",
            "cmd: go build {{.FLAGS}} ./...\n",
            "# the name is {{ item }}\na: 1 # {{ item }}\n",
            "run: |\n  echo {{ item }}\n\n  {% if a %}\nb: 1\n",
            "- run: |\n    {{ item }}\n  b: 1\n- >-\n  {{ item }}\n",
            "a: !!str \"{{ item }}\"\nb: &b '{{ item }}'\n",
        ] {
            assert!(!has_mark_outside_texts(text), "{text}");
        }
    }

    #[test]
    fn a_mark_in_the_place_of_a_value_or_a_line_makes_a_template() {
        for text in [
            "a: {{ item }}\n",
            "{{ item }}: 1\n",
            "{{- if .Values.big }}\na: 1\n{{- end }}\n",
            "- {{ item }}/b\n",
            "a: [{{ item }}, 1]\n",
            "a: b {{ c | default: 1 }}\n",
            "a: b{% if c %}d{% endif %}\n",
            "<% if c %>\na: 1\n",
            "# {% if c %}\na: 1\n",
            "a: it's {{ b }} or\nc: {{ d }}\n",
            "- run: |\n    a\n  b: {{ c }}\n",
            "a: \"b\"\nc: !!str {{ d }}\n",
        ] {
            assert!(has_mark_outside_texts(text), "{text}");
        }
    }
}
