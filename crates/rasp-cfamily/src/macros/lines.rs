use super::Source;

const LINE: &str = "__LINE__";
const ONLY_NAMING: [&str; 5] = ["ifdef", "ifndef", "elifdef", "elifndef", "undef"];

impl Source<'_> {
    pub fn line_numbers(&self) -> Vec<(usize, usize)> {
        let readers = self
            .definitions
            .iter()
            .filter(|definition| definition.body.clone().any(|at| self.code(at) == LINE))
            .map(|definition| definition.name)
            .collect();
        let readers = self.with_users(readers);
        let mut definitions = self.definitions.iter().peekable();
        let mut numbers = Vec::new();
        let mut line = 1;
        let mut counted = 0;
        let mut at = 0;
        let mut is_condition = false;
        while let Some(word) = self.words.get(at) {
            if word.breaks {
                let directive = if self.code(at) == "#" {
                    self.code(at + 1)
                } else {
                    ""
                };
                if ONLY_NAMING.contains(&directive) {
                    at = self.end_of_line(at + 1);
                    continue;
                }
                is_condition = matches!(directive, "if" | "elif");
            }
            if is_condition && self.code(at) == "defined" {
                at += if self.code(at + 1) == "(" { 3 } else { 2 };
                continue;
            }
            if let Some(definition) = definitions.next_if(|definition| definition.at == at) {
                at = definition.body.end;
                continue;
            }
            let code = self.code(at);
            let end = if code == LINE {
                Some(at)
            } else if !readers.contains(code) {
                None
            } else if self.code(at + 1) == "(" {
                self.partner(at + 1)
            } else {
                Some(at)
            };
            if let Some(last) = end.and_then(|end| self.words.get(end)) {
                line += self.lines_between(counted, word.start);
                counted = word.start;
                numbers.push((line, line + self.lines_between(word.start, last.start)));
            }
            at += 1;
        }
        numbers
    }

    fn lines_between(&self, start: usize, end: usize) -> usize {
        self.text
            .get(start..end)
            .unwrap_or_default()
            .matches('\n')
            .count()
    }
}
