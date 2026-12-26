use std::path::{Path, PathBuf};

fn is_page(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("html") || extension.eq_ignore_ascii_case("htm")
    })
}

fn is_another_kind_of_file(name: &str) -> bool {
    !is_page(name)
        && name.rsplit_once('.').is_some_and(|(_, extension)| {
            (1..=6).contains(&extension.len())
                && extension.starts_with(|c: char| c.is_ascii_alphabetic())
                && extension.chars().all(|c| c.is_ascii_alphanumeric())
        })
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Written {
    pub(super) path: String,
    pub(super) up: usize,
    pub(super) loose: bool,
}

impl Written {
    pub(super) fn read(raw: &str, loose: bool) -> Option<Self> {
        const OPEN: [char; 11] = ['$', '{', '}', '%', '*', '?', '(', ')', '[', ']', '#'];
        const LONGEST: usize = 400;
        if raw.len() > LONGEST {
            return None;
        }
        let mut loose = loose;
        let mut up = 0;
        let mut pieces: Vec<&str> = Vec::new();
        for piece in raw.trim().split(['/', '\\']) {
            match piece {
                "" | "." => {}
                ".." if pieces.is_empty() => up += 1,
                ".." => drop(pieces.pop()),
                _ if !piece.contains(OPEN) => pieces.push(piece),
                _ if pieces.is_empty() => loose = true,
                _ if is_another_kind_of_file(piece) => return None,
                _ => break,
            }
        }
        if is_another_kind_of_file(pieces.last()?) {
            return None;
        }
        Some(Self {
            path: pieces.join("/"),
            up: if loose { 0 } else { up },
            loose,
        })
    }

    pub(super) fn below(&self, base: &Path) -> Option<PathBuf> {
        Some(base.ancestors().nth(self.up)?.join(&self.path))
    }

    pub(super) fn is_page(&self) -> bool {
        is_page(&self.path)
    }

    pub(super) fn is_page_of_any_folder(&self) -> bool {
        self.loose && self.is_page() && !self.path.contains('/')
    }
}

pub(super) fn ends_like_a_page(raw: &str) -> bool {
    is_page(raw)
}

#[cfg(test)]
pub(super) fn reaches<'a>(written: impl IntoIterator<Item = &'a Written>, folder: &str) -> bool {
    written.into_iter().any(|written| {
        written.path == folder
            || (written.is_page() && Path::new(&written.path).parent() == Some(Path::new(folder)))
    })
}

#[cfg(test)]
mod tests {
    use super::Written;

    #[test]
    fn paths_are_read_as_far_as_they_are_known() {
        for (raw, path) in [
            ("../docs/", Some(("docs", false))),
            ("x/../../docs", Some(("docs", false))),
            ("./docs/a/../b", Some(("docs/b", false))),
            ("$ROOT/docs", Some(("docs", true))),
            ("docs/${name}.html", Some(("docs", false))),
            ("docs/%s/index.html", Some(("docs", false))),
            ("docs/*.html", Some(("docs", false))),
            ("docs/*.map", None),
            ("docs/a.css", None),
            ("docs\\api", Some(("docs/api", false))),
            ("${OUT}/index.html", Some(("index.html", true))),
            ("..", None),
            ("", None),
        ] {
            let found = Written::read(raw, false);
            let found = found
                .as_ref()
                .map(|found| (found.path.as_str(), found.loose));
            assert_eq!(found, path, "{raw}");
        }
    }
}
