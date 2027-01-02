use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

const NAME: &str = ".lycheecache";

#[derive(Debug, Default)]
pub(crate) struct Cache {
    file: PathBuf,
    pages: BTreeMap<String, (u16, u64)>,
    is_changed: bool,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn row(line: &str) -> Option<(String, (u16, u64))> {
    let (rest, time) = line.rsplit_once(',')?;
    let (url, code) = rest.rsplit_once(',')?;
    let quoted = url.strip_prefix('"').and_then(|url| url.strip_suffix('"'));
    let url = quoted.map_or_else(|| url.to_owned(), |url| url.replace("\"\"", "\""));
    Some((url, (code.parse().ok()?, time.parse().ok()?)))
}

impl Cache {
    pub(crate) fn read(
        root: &std::path::Path,
        most: Duration,
        is_good: impl Fn(u16) -> bool,
    ) -> Self {
        let file = root.join(NAME);
        let text = rasp_write::own_text(&file).unwrap_or_default();
        let now = now();
        let oldest = now.saturating_sub(most.as_secs());
        let pages = text
            .lines()
            .filter_map(row)
            .filter(|(_, (code, time))| (oldest..=now).contains(time) && is_good(*code))
            .collect();
        Self {
            file,
            pages,
            is_changed: false,
        }
    }

    pub(crate) fn holds(&self, url: &str) -> bool {
        self.pages.contains_key(url)
    }

    pub(crate) fn add(&mut self, url: &str, code: u16) {
        _ = self.pages.insert(url.to_owned(), (code, now()));
        self.is_changed = true;
    }

    pub(crate) fn save(&self) -> io::Result<()> {
        if !self.is_changed {
            return Ok(());
        }
        let mut text = String::new();
        for (url, (code, time)) in &self.pages {
            let needs_quotes = url.contains([',', '"']);
            let url = if needs_quotes {
                format!("\"{}\"", url.replace('"', "\"\""))
            } else {
                url.clone()
            };
            _ = writeln!(text, "{url},{code},{time}");
        }
        rasp_write::replace(&self.file, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Duration = Duration::from_hours(24);

    #[test]
    fn pages_are_kept_for_a_while() {
        let folder = tempfile::tempdir().unwrap();
        let old = now() - 2 * DAY.as_secs();
        let later = now() + DAY.as_secs();
        let text = format!(
            "https://later.dev/,200,{later}\nhttps://old.dev/,200,{old}\nhttps://gone.dev/,404,{new}\nhttps://new.dev/,200,{new}\n\"https://a.dev/?a,b\",200,{new}\nhttps://x.dev/,Excluded,{new}\nbroken\n",
            new = now()
        );
        std::fs::write(folder.path().join(NAME), text).unwrap();
        let mut cache = Cache::read(folder.path(), DAY, |code| code == 200);
        for (url, wanted) in [
            ("https://old.dev/", false),
            ("https://later.dev/", false),
            ("https://gone.dev/", false),
            ("https://new.dev/", true),
            ("https://a.dev/?a,b", true),
            ("https://x.dev/", false),
        ] {
            assert_eq!(cache.holds(url), wanted, "{url}");
        }
        cache.add("https://c.dev/?\"x\"", 200);
        cache.save().unwrap();
        let again = Cache::read(folder.path(), DAY, |_| true);
        assert!(again.holds("https://c.dev/?\"x\"") && again.holds("https://a.dev/?a,b"));
        assert!(!again.holds("https://old.dev/"));
    }
}
