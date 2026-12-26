use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::gate::Untouched;
use super::tree::Stamp;

const MOST_ROUNDS: usize = 5;
const TRIES_OF_A_FIGHT: usize = 6;
const FIRST_PAUSE: Duration = Duration::from_millis(250);
const LAST_PAUSE: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Copy)]
pub(super) struct Text {
    pub(super) content: u128,
    pub(super) stamp: Option<Stamp>,
}

pub(super) type Texts = BTreeMap<PathBuf, Text>;

#[derive(Debug, Default)]
pub(super) struct Own {
    written: BTreeMap<PathBuf, u128>,
    tries: BTreeMap<PathBuf, Vec<Text>>,
    unsure: BTreeSet<PathBuf>,
    unfixed: BTreeSet<PathBuf>,
    unsettled: Unsettled,
}

#[derive(Debug, Default)]
pub(super) struct Unsettled {
    pub(super) again: BTreeSet<PathBuf>,
    pub(super) pause: Duration,
    pub(super) given_up: BTreeSet<PathBuf>,
    pub(super) later: BTreeSet<PathBuf>,
}

#[derive(Debug, Default)]
pub(super) struct Settled {
    texts: Texts,
    left: BTreeSet<PathBuf>,
    later: BTreeSet<PathBuf>,
    unsure: BTreeSet<PathBuf>,
    failed: BTreeSet<PathBuf>,
    rounds: BTreeMap<PathBuf, Vec<Text>>,
}

pub(super) fn until_settled<State>(
    state: &mut State,
    files: &BTreeSet<PathBuf>,
    mut read: impl FnMut(&mut State, &BTreeSet<PathBuf>) -> Texts,
    mut write: impl FnMut(&mut State, &BTreeSet<PathBuf>) -> Option<Untouched>,
) -> Option<Settled> {
    let mut settled = Settled {
        texts: read(state, files),
        left: files.clone(),
        ..Settled::default()
    };
    let mut rewritten = BTreeSet::new();
    for _ in 0..MOST_ROUNDS {
        let untouched = write(state, &settled.left)?;
        settled.failed.retain(|path| !settled.left.contains(path));
        settled.failed.extend(untouched.failed.iter().cloned());
        settled.left.retain(|path| !untouched.holds(path));
        for (path, text) in read(state, &(&untouched.later | &untouched.by_git)) {
            let before = settled.texts.remove(&path);
            if before.is_some_and(|before| before.content != text.content) {
                settled.rounds.entry(path).or_default().push(text);
            }
        }
        settled.texts.retain(|path, _| !untouched.holds(path));
        settled.later.extend(untouched.later);
        let now = read(state, &settled.left);
        for path in std::mem::take(&mut settled.left) {
            if !now.contains_key(&path) {
                _ = settled.texts.remove(&path);
                _ = settled.later.insert(path);
            }
        }
        for (path, text) in now {
            settled.rounds.entry(path.clone()).or_default().push(text);
            let before = settled.texts.insert(path.clone(), text);
            let holds_the_same = before.is_some_and(|before| before.content == text.content);
            let is_the_same =
                before.is_some_and(|before| holds_the_same && before.stamp == text.stamp);
            if is_the_same {
                _ = settled.unsure.remove(&path);
                continue;
            }
            if holds_the_same && !rewritten.insert(path.clone()) {
                _ = settled.unsure.insert(path);
                continue;
            }
            if !holds_the_same {
                _ = rewritten.remove(&path);
            }
            _ = settled.left.insert(path);
        }
        if settled.left.is_empty() {
            break;
        }
    }
    Some(settled)
}

fn is_a_fight(rounds: &[Text]) -> bool {
    let contents: BTreeSet<u128> = rounds.iter().map(|text| text.content).collect();
    let grows = rounds.windows(2).all(|pair| {
        matches!(pair, [one, two] if one.stamp.zip(two.stamp).is_some_and(|(one, two)| one.len < two.len))
    });
    rounds.len() >= MOST_ROUNDS * TRIES_OF_A_FIGHT && (contents.len() * 2 <= rounds.len() || grows)
}

fn pause_after(rounds: usize) -> Duration {
    (0..rounds)
        .step_by(MOST_ROUNDS)
        .skip(1)
        .fold(FIRST_PAUSE, |pause, _| (pause * 2).min(LAST_PAUSE))
}

impl Own {
    pub(super) fn holds(&self, path: &Path, content: Option<u128>) -> bool {
        content.is_some() && self.written.get(path).copied() == content
    }

    pub(super) fn forget(&mut self, path: &Path) {
        _ = self.written.remove(path);
        drop(self.tries.remove(path));
        _ = self.unsure.remove(path);
        _ = self.unfixed.remove(path);
    }

    pub(super) fn owes(&self, path: &Path) -> bool {
        self.unfixed.contains(path)
    }

    fn add_tries(&mut self, path: &Path, new: Vec<Text>) -> &[Text] {
        let rounds = self.tries.entry(path.to_path_buf()).or_default();
        rounds.extend(new);
        let most = MOST_ROUNDS * TRIES_OF_A_FIGHT;
        drop(rounds.drain(..rounds.len().saturating_sub(most)));
        rounds
    }

    pub(super) fn settle(&mut self, mut settled: Settled) {
        for path in settled.later {
            let new = settled.rounds.remove(&path).unwrap_or_default();
            if let Some(last) = new.last().copied()
                && is_a_fight(self.add_tries(&path, new))
            {
                drop(self.tries.remove(&path));
                _ = self.written.insert(path.clone(), last.content);
                _ = self.unfixed.insert(path.clone());
                _ = self.unsettled.given_up.insert(path);
            } else {
                _ = self.written.remove(&path);
                _ = self.unsettled.later.insert(path);
            }
        }
        for (path, text) in settled.texts {
            _ = if settled.failed.contains(&path) || settled.left.contains(&path) {
                self.unfixed.insert(path.clone())
            } else {
                self.unfixed.remove(&path)
            };
            if settled.left.contains(&path) {
                let new = settled.rounds.remove(&path).unwrap_or_default();
                let rounds = self.add_tries(&path, new);
                if !is_a_fight(rounds) {
                    let pause = pause_after(rounds.len());
                    self.unsettled.pause = self.unsettled.pause.max(pause);
                    _ = self.unsettled.again.insert(path.clone());
                    _ = self.written.remove(&path);
                    continue;
                }
                _ = self.unsettled.given_up.insert(path.clone());
            }
            if settled.unsure.contains(&path) && self.unsure.insert(path.clone()) {
                self.unsettled.pause = self.unsettled.pause.max(FIRST_PAUSE);
                _ = self.unsettled.again.insert(path.clone());
                _ = self.written.remove(&path);
                continue;
            }
            _ = self.unsure.remove(&path);
            drop(self.tries.remove(&path));
            _ = self.written.insert(path, text.content);
        }
    }

    pub(super) fn is_settled(&self) -> bool {
        self.unsettled.again.is_empty() && self.unsettled.later.is_empty()
    }

    pub(super) fn take_unsettled(&mut self) -> Unsettled {
        std::mem::take(&mut self.unsettled)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::super::job::texts;
    use super::*;

    struct File {
        _folder: tempfile::TempDir,
        path: PathBuf,
    }

    fn modified(path: &Path) -> Option<std::time::SystemTime> {
        std::fs::metadata(path).ok()?.modified().ok()
    }

    impl File {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("a");
            Self {
                _folder: folder,
                path,
            }
        }

        fn save(&self, text: &str) {
            let saved = self.path.with_extension("new");
            std::fs::write(&saved, text).unwrap();
            while modified(&saved) == modified(&self.path) {
                std::thread::sleep(Duration::from_millis(1));
                std::fs::write(&saved, text).unwrap();
            }
            std::fs::rename(saved, &self.path).unwrap();
        }

        fn read(&self) -> String {
            std::fs::read_to_string(&self.path).unwrap()
        }

        fn settle(&self, saves: &[&str], fix: impl Fn(&str) -> String) -> (usize, Settled) {
            let mut saves: VecDeque<&str> = saves.iter().copied().collect();
            let mut rounds = 0;
            let settled = until_settled(
                &mut rounds,
                &BTreeSet::from([self.path.clone()]),
                |_, files| texts(files),
                |rounds, _| {
                    *rounds += 1;
                    let text = self.read();
                    let fixed = fix(&text);
                    if fixed != text {
                        self.save(&fixed);
                    }
                    if let Some(text) = saves.pop_front() {
                        self.save(text);
                    }
                    Some(Untouched::default())
                },
            );
            (rounds, settled.unwrap())
        }
    }

    #[test]
    fn a_file_is_written_until_a_round_leaves_it_alone() {
        let file = File::new();
        let trim = |text: &str| text.trim().to_owned();
        for (saves, rounds) in [
            (&["a"][..], 1),
            (&["a "], 2),
            (&["a ", "b "], 3),
            (&["a ", "a "], 3),
            (&["a ", "a ", "b ", "b "], 5),
        ] {
            file.save(saves[0]);
            let (took, settled) = file.settle(&saves[1..], trim);
            assert_eq!((took, settled.left.len()), (rounds, 0), "{saves:?}");
            assert_eq!(file.read(), saves[saves.len() - 1].trim());
        }
    }

    #[test]
    fn a_tool_that_writes_what_was_there_settles() {
        let file = File::new();
        file.save("a");
        let same = ["a"; 9];
        let (rounds, settled) = file.settle(&same, str::to_owned);
        assert_eq!((rounds, settled.left.len()), (2, 0));
    }

    #[test]
    fn a_file_that_may_not_be_written_now_is_not_our_own() {
        let file = File::new();
        file.save("a ");
        let files = BTreeSet::from([file.path.clone()]);
        for is_later in [true, false] {
            let settled = until_settled(
                &mut (),
                &files,
                |(), files| texts(files),
                |(), files| {
                    let (later, by_git) = if is_later {
                        (files.clone(), BTreeSet::new())
                    } else {
                        (BTreeSet::new(), files.clone())
                    };
                    Some(Untouched {
                        later,
                        by_git,
                        ..Untouched::default()
                    })
                },
            );
            let mut own = Own::default();
            own.settle(settled.unwrap());
            assert!(!own.holds(&file.path, Some(crate::cache::content(b"a "))));
            let unsettled = own.take_unsettled();
            assert_eq!(unsettled.later.contains(&file.path), is_later);
            assert!(unsettled.again.is_empty());
        }
    }

    fn tries(own: &mut Own, file: &File, mut next: impl FnMut(&str) -> String) -> Vec<u128> {
        let mut pauses = Vec::new();
        let next = std::cell::RefCell::new(&mut next);
        for _ in 0..12 {
            let (_, settled) = file.settle(&[], |text| next.borrow_mut()(text));
            own.settle(settled);
            let found = own.take_unsettled();
            let content = crate::cache::content(file.read().as_bytes());
            assert_eq!(own.holds(&file.path, Some(content)), found.again.is_empty());
            if found.again.is_empty() {
                assert!(found.given_up.contains(&file.path));
                return pauses;
            }
            pauses.push(found.pause.as_millis());
        }
        pauses
    }

    #[test]
    fn a_fight_ends_and_a_busy_writer_does_not() {
        let file = File::new();
        let mut own = Own::default();
        let short = [250, 500, 1000, 2000, 4000];
        file.save("a");
        let turns = |text: &str| if text == "a" { "b" } else { "a" }.to_owned();
        assert_eq!(tries(&mut own, &file, turns), short);
        let grows = |text: &str| format!("{text}a");
        assert_eq!(tries(&mut own, &file, grows), short);
        let mut saves = 100;
        let busy = |_: &str| {
            saves += 1;
            saves.to_string()
        };
        assert_eq!(tries(&mut own, &file, busy).len(), 12);
    }

    fn settle_once(own: &mut Own, file: &File, run: impl FnMut() -> Untouched) -> Unsettled {
        let mut run = run;
        let files = BTreeSet::from([file.path.clone()]);
        let settled = until_settled(
            &mut (),
            &files,
            |(), files| texts(files),
            |(), _| Some(run()),
        );
        own.settle(settled.unwrap());
        own.take_unsettled()
    }

    fn is_own(own: &Own, file: &File) -> bool {
        own.holds(
            &file.path,
            Some(crate::cache::content(file.read().as_bytes())),
        )
    }

    #[test]
    fn a_file_that_is_away_after_its_fix_is_looked_at_again() {
        let file = File::new();
        let mut own = Own::default();
        file.save("a ");
        let away = file.path.with_extension("away");
        let unsettled = settle_once(&mut own, &file, || {
            std::fs::rename(&file.path, &away).unwrap();
            Untouched::default()
        });
        std::fs::rename(&away, &file.path).unwrap();
        assert!(unsettled.later.contains(&file.path));
        assert!(!is_own(&own, &file));
    }

    #[test]
    #[cfg(unix)]
    fn a_file_that_is_away_while_the_tool_looks_gets_another_round() {
        let file = File::new();
        let mut own = Own::default();
        file.save("a ");
        let away = file.path.with_extension("away");
        let mut rounds = 0;
        let unsettled = settle_once(&mut own, &file, || {
            rounds += 1;
            if rounds == 1 {
                std::fs::rename(&file.path, &away).unwrap();
                std::thread::sleep(Duration::from_millis(20));
                std::fs::rename(&away, &file.path).unwrap();
            } else {
                let text = file.read();
                if text != text.trim() {
                    file.save(text.trim());
                }
            }
            Untouched::default()
        });
        assert_eq!(file.read(), "a");
        assert!(is_own(&own, &file) && unsettled.again.is_empty());
    }

    #[test]
    fn a_text_that_comes_back_in_every_round_is_looked_at_once_more() {
        let file = File::new();
        let mut own = Own::default();
        file.save("a ");
        let unsettled = settle_once(&mut own, &file, || {
            file.save("a");
            file.save("a ");
            Untouched::default()
        });
        assert!(unsettled.again.contains(&file.path));
        assert!(!is_own(&own, &file));
        for is_unsure in [false, true, false] {
            let unsettled = settle_once(&mut own, &file, || {
                file.save("a ");
                Untouched::default()
            });
            assert_eq!(unsettled.again.contains(&file.path), is_unsure);
            assert_eq!(is_own(&own, &file), !is_unsure);
        }
    }

    #[test]
    fn a_fix_that_failed_is_owed_until_it_works() {
        let file = File::new();
        let mut own = Own::default();
        file.save("a ");
        for has_failed in [true, false] {
            let unsettled = settle_once(&mut own, &file, || {
                let mut untouched = Untouched::default();
                if has_failed {
                    _ = untouched.failed.insert(file.path.clone());
                }
                untouched
            });
            assert!(own.is_settled() && unsettled.again.is_empty());
            assert_eq!(own.owes(&file.path), has_failed);
        }
    }

    #[test]
    fn a_fight_ends_where_every_write_has_to_wait() {
        let file = File::new();
        let mut own = Own::default();
        file.save("a");
        let files = BTreeSet::from([file.path.clone()]);
        let mut runs = 0;
        loop {
            runs += 1;
            assert!(runs < 100);
            let settled = until_settled(
                &mut (),
                &files,
                |(), files| texts(files),
                |(), left| {
                    if !left.is_empty() {
                        file.save(if file.read() == "a" { "b" } else { "a" });
                    }
                    Some(Untouched {
                        later: left.clone(),
                        ..Untouched::default()
                    })
                },
            );
            own.settle(settled.unwrap());
            let unsettled = own.take_unsettled();
            if !unsettled.given_up.is_empty() {
                break;
            }
            assert_eq!(unsettled.later, files);
        }
        assert_eq!(runs, 30);
        let content = crate::cache::content(file.read().as_bytes());
        assert!(own.holds(&file.path, Some(content)));
        assert!(own.owes(&file.path));
    }
}
