use rasp_diff::{Changes, count, merge, myers, patience};
use similar::{Algorithm, ChangeTag, TextDiff, TextMerge};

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

fn assert_same(before: &[usize], after: &[usize], name: &str) {
    let (before, after) = (text(before), text(after));
    assert_eq!(count(&before, &after), expected(&before, &after), "{name}");
    assert_eq!(count(&after, &before), expected(&after, &before), "{name}");
}

#[test]
fn long_files_with_long_equal_runs_are_counted_like_similar_counts_them() {
    let mut random = Random(7);
    for (size, percent) in [(36_000, 10), (50_000, 4)] {
        let before: Vec<_> = (0..size).map(|_| random.below(20_000)).collect();
        let after: Vec<_> = before
            .iter()
            .map(|line| {
                if random.below(100) < percent {
                    random.below(20_000)
                } else {
                    *line
                }
            })
            .collect();
        assert_same(&before, &after, &format!("{size} lines"));
    }
}

#[test]
fn lines_put_before_an_equal_run_are_counted_like_similar_counts_them() {
    for lines in [96, 97, 200, 768, 900] {
        for common in [95, 96, 767, 768, lines] {
            for added in [0, 1, 3, 5] {
                for more in [lines - 1, lines, 2 * lines] {
                    let before: Vec<_> = (0..lines).collect();
                    let after: Vec<_> = (5000..5000 + added)
                        .chain(0..common.min(lines))
                        .chain(9000..9000 + more)
                        .collect();
                    assert_same(&before, &after, &format!("{lines} {common} {added} {more}"));
                }
            }
        }
    }
}

#[test]
fn sizes_at_the_limits_are_counted_like_similar_counts_them() {
    let mut random = Random(11);
    for old in [1, 63, 64, 65, 511, 512, 513] {
        for new in [1, 99, 100, 101, 511, 512, 513, 5000] {
            for words in [3, 30, 3000] {
                let before: Vec<_> = (0..old).map(|_| random.below(words)).collect();
                let after: Vec<_> = (0..new).map(|_| random.below(words)).collect();
                assert_same(&before, &after, &format!("{old} {new} {words}"));
            }
        }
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

#[test]
fn random_edits_give_the_operations_of_similar() {
    let mut random = Random(0x1234_5678_9ABC_DEF1);
    for round in 0..3000 {
        let size = random.one_of(&[1, 8, 60, 300]);
        let words = random.one_of(&[2, 5, 30, 400]);
        let old: Vec<_> = (0..random.below(size + 1))
            .map(|_| random.below(words))
            .collect();
        let new = random.edited(&old, words);
        let expected = similar::capture_diff_slices(Algorithm::Myers, &old, &new);
        assert_eq!(myers(&old, &new, None), expected, "{round}");
        let expected = similar::capture_diff_slices(Algorithm::Patience, &old, &new);
        assert_eq!(patience(&old, &new), expected, "{round}");
    }
}

#[test]
fn three_texts_are_merged_like_similar_merges_them() {
    let mut random = Random(0x0FED_CBA9_8765_4321);
    let (mut joined, mut conflicts) = (0, 0);
    for round in 0..20_000 {
        let size = random.one_of(&[1, 4, 8, 60, 300]);
        let words = random.one_of(&[2, 5, 30, 400]);
        let lines: Vec<_> = (0..random.below(size + 1))
            .map(|_| random.below(words))
            .collect();
        let mut texts = [
            text(&lines),
            text(&random.edited(&lines, words)),
            text(&random.edited(&lines, words)),
        ];
        for text in &mut texts {
            match random.below(8) {
                0 => _ = text.pop(),
                1 => *text = text.replace('\n', "\r\n"),
                _ => {}
            }
        }
        let [base, one, other] = &texts;
        let expected = TextMerge::from_lines(base.as_str(), one.as_str(), other.as_str());
        let expected = (!expected.is_conflicted()).then(|| expected.to_string());
        *(if expected.is_some() {
            &mut joined
        } else {
            &mut conflicts
        }) += 1;
        assert_eq!(merge(base, one, other), expected, "{round} {texts:?}");
    }
    assert!(joined > 1000 && conflicts > 1000, "{joined} {conflicts}");
}
