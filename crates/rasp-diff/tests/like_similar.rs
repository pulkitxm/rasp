use rasp_diff::{Changes, count};
use similar::{ChangeTag, TextDiff};

fn expected(before: &str, after: &str) -> Changes {
    let mut changes = Changes {
        added: 0,
        removed: 0,
    };
    for change in TextDiff::from_lines(before, after).iter_all_changes() {
        match change.tag() {
            ChangeTag::Insert => changes.added += 1,
            ChangeTag::Delete => changes.removed += 1,
            ChangeTag::Equal => {}
        }
    }
    changes
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % limit as u64) as usize
    }

    fn one_of(&mut self, choices: &[usize]) -> usize {
        choices[self.below(choices.len())]
    }

    fn edited(&mut self, lines: &[usize], words: usize) -> Vec<usize> {
        let percent = self.one_of(&[1, 3, 10, 40, 90, 100]);
        let has_blocks = self.below(3) == 0;
        let mut edited = Vec::new();
        for line in lines {
            if has_blocks && self.below(lines.len()) == 0 {
                let block = self.below(2 * lines.len());
                edited.extend((0..block).map(|_| self.below(words)));
            }
            if self.below(100) >= percent {
                edited.push(*line);
                continue;
            }
            match self.below(4) {
                0 => {}
                1 => edited.extend([*line, self.below(words)]),
                2 => edited.push(1_000_000 + *line),
                _ => {
                    for _ in 0..self.below(6) {
                        edited.push(self.below(2 * words));
                    }
                }
            }
        }
        edited
    }
}

fn text(lines: &[usize]) -> String {
    let lines: Vec<_> = lines.iter().map(|line| format!("{line}\n")).collect();
    lines.concat()
}

#[test]
fn random_edits_are_counted_like_similar_counts_them() {
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    for round in 0..400 {
        let size = random.one_of(&[1, 8, 60, 300, 1500, 5000]);
        let words = random.one_of(&[2, 5, 30, 400, 20_000]);
        let lines: Vec<_> = (0..1 + random.below(size))
            .map(|_| random.below(words))
            .collect();
        let (before, after) = (text(&lines), text(&random.edited(&lines, words)));
        assert_eq!(count(&before, &after), expected(&before, &after), "{round}");
        assert_eq!(count(&after, &before), expected(&after, &before), "{round}");
    }
}

#[test]
fn every_kind_of_line_ending_is_a_line() {
    for (before, after) in [
        ("", ""),
        ("", "a"),
        ("a", ""),
        ("a", "a\n"),
        ("a\r\nb\r\n", "a\nb\n"),
        ("a\rb\r\r\n", "a\rb\n\r"),
        ("\u{feff}a\nb", "a\nb"),
        ("\u{e9}\n\u{1f600}\n", "\u{1f600}\n\u{e9}\n"),
        ("a\0b\nc\n", "a\0b\nd\n"),
    ] {
        assert_eq!(
            count(before, after),
            expected(before, after),
            "{before:?} {after:?}"
        );
    }
}

#[test]
fn a_file_in_which_every_line_changes_is_counted() {
    let before: String = "  let a = 1;\n  call(a);\n  }\n".repeat(20_000);
    let after = before.replace("  ", "\t");
    let changes = Changes {
        added: 60_000,
        removed: 60_000,
    };
    assert_eq!(count(&before, &after), changes);
    assert_eq!(expected(&before, &after), changes);
}
