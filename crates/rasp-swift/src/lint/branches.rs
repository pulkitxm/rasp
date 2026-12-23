use std::ops::Range;

const COMPILER_VERSION: [usize; 2] = [6, 4];
const OLDEST_LANGUAGE_VERSION: [usize; 2] = [5, 0];

#[derive(Default)]
struct Block {
    is_versioned: bool,
    has_active_branch: bool,
    skipped_from: Option<(usize, usize)>,
}

#[derive(Clone, Copy, Default)]
struct Verdict {
    is_versioned: bool,
    is_active: Option<bool>,
}

struct Condition<'a>(&'a str);

pub fn without_skipped_branches(source: &str) -> Option<(String, Vec<Range<usize>>)> {
    let mut readable = source.as_bytes().to_vec();
    let mut skipped = Vec::new();
    let mut open: Vec<Block> = Vec::new();
    let mut end = 0;
    for (index, line) in source.split_inclusive('\n').enumerate() {
        let start = end;
        end += line.len();
        let text = line.trim();
        let length = text
            .find(|next: char| next != '#' && !next.is_ascii_alphabetic())
            .unwrap_or(text.len());
        let (directive, condition) = text.split_at(length);
        if !["#if", "#elseif", "#else", "#endif"].contains(&directive) {
            continue;
        }
        let mut block = if directive == "#if" {
            Block::default()
        } else {
            open.pop()?
        };
        if let Some((first_line, from)) = block.skipped_from.take() {
            for byte in &mut readable[from..start] {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
            skipped.push(first_line..index + 2);
        }
        if directive == "#endif" {
            continue;
        }
        let mut is_active = None;
        if directive != "#else" {
            let verdict = Condition(condition).any();
            block.is_versioned = verdict.is_versioned;
            is_active = verdict.is_active;
        }
        if block.is_versioned && (block.has_active_branch || is_active == Some(false)) {
            block.skipped_from = Some((index + 2, end));
        }
        block.has_active_branch |= is_active == Some(true);
        open.push(block);
    }
    let readable = String::from_utf8(readable).ok()?;
    (!skipped.is_empty()).then_some((readable, skipped))
}

impl<'a> Condition<'a> {
    fn eat(&mut self, text: &str) -> bool {
        let rest = self.0.trim_start().strip_prefix(text);
        self.0 = rest.unwrap_or(self.0);
        rest.is_some()
    }

    fn any(&mut self) -> Verdict {
        let mut left = self.all();
        while self.eat("||") {
            let right = self.all();
            left = Verdict {
                is_versioned: left.is_versioned && right.is_versioned,
                is_active: match (left.is_active, right.is_active) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                },
            };
        }
        left
    }

    fn all(&mut self) -> Verdict {
        let mut left = self.single();
        while self.eat("&&") {
            let right = self.single();
            left = Verdict {
                is_versioned: left.is_versioned || right.is_versioned,
                is_active: match (left.is_active, right.is_active) {
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    (Some(true), Some(true)) => Some(true),
                    _ => None,
                },
            };
        }
        left
    }

    fn single(&mut self) -> Verdict {
        if self.eat("!") {
            let inner = self.single();
            return Verdict {
                is_active: inner.is_active.map(|is_active| !is_active),
                ..inner
            };
        }
        if self.eat("(") {
            let inner = self.any();
            _ = self.eat(")");
            return inner;
        }
        let name = self.name();
        if !self.eat("(") {
            return Verdict::default();
        }
        let (arguments, rest) = self.0.split_once(')').unwrap_or((self.0, ""));
        self.0 = rest;
        let is_newer = match name {
            "compiler" => |version: [usize; 2]| Some(version <= COMPILER_VERSION),
            "swift" => |version: [usize; 2]| match version {
                version if version <= OLDEST_LANGUAGE_VERSION => Some(true),
                version if version > COMPILER_VERSION => Some(false),
                _ => None,
            },
            _ => return Verdict::default(),
        };
        Verdict {
            is_versioned: true,
            is_active: match arguments.trim() {
                text if text.starts_with(">=") => version(&text[2..]).and_then(is_newer),
                text if text.starts_with('<') => version(&text[1..])
                    .and_then(is_newer)
                    .map(|is_newer| !is_newer),
                _ => None,
            },
        }
    }

    fn name(&mut self) -> &'a str {
        let text = self.0.trim_start();
        let length = text
            .find(|next: char| next != '_' && !next.is_alphanumeric())
            .unwrap_or(text.len());
        let (name, rest) = text.split_at(length);
        self.0 = rest;
        name
    }
}

fn version(text: &str) -> Option<[usize; 2]> {
    let mut parts = text.trim().split('.').map(str::parse);
    let major = parts.next()?.ok()?;
    let minor = parts.next().unwrap_or(Ok(0)).ok()?;
    Some([major, minor])
}

#[cfg(test)]
mod tests {
    use super::without_skipped_branches;

    const BROKEN: &str = "let a = new syntax (\n";

    fn is_skipped(source: &str) -> bool {
        without_skipped_branches(source).is_some_and(|(readable, _)| !readable.contains("syntax"))
    }

    #[test]
    fn branches_for_other_compilers_are_blank() {
        for start in [
            "#if compiler(>=99)",
            "#if compiler(<5.1)",
            "#if swift(>=99)",
            "#if !compiler(>=5)",
            "#if os(macOS) && compiler(>=99)",
            "#if compiler(<5) || (swift(<5))",
            "#if compiler(>=5)\n#else",
            "#if FOO\n#elseif compiler(>=5)\n#else",
            "#if compiler(>=5)\n#elseif compiler(>=4)",
        ] {
            assert!(is_skipped(&format!("{start}\n{BROKEN}#endif\n")), "{start}");
        }
    }

    #[test]
    fn branches_that_the_compiler_reads_stay() {
        for start in [
            "#if os(macOS)",
            "#if compiler(>=6.4)",
            "#if swift(>=6)",
            "#if os(macOS) && compiler(>=5)",
            "#if canImport(A) || compiler(>=99)",
            "#if swift(<5)\n#elseif FOO",
            "#if os(Linux) || compiler(<5)\n#else",
        ] {
            assert!(
                !is_skipped(&format!("{start}\n{BROKEN}#endif\n")),
                "{start}"
            );
        }
    }

    #[test]
    fn every_other_byte_stays_in_its_place() {
        let source = "a\n#if compiler(>=99)\n\u{e9}b\n#endif\nc\n";
        let (readable, lines) = without_skipped_branches(source).unwrap();
        assert_eq!(readable, "a\n#if compiler(>=99)\n   \n#endif\nc\n");
        assert_eq!(lines, [3..5]);
    }
}
