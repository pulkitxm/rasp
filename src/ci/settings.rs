use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use toml_edit::{DocumentMut, Item, Table};

use crate::config::{Config, FILE_NAMES};

const BOM: &str = "\u{feff}";
const END: &str = "[rasp-ci-end-of-file]\n";

#[derive(Debug)]
pub(super) struct File {
    root: PathBuf,
    pub(super) name: &'static str,
    before: String,
}

#[derive(Debug)]
pub(super) struct Change {
    root: PathBuf,
    name: &'static str,
    before: String,
    after: String,
}

fn parsed(root: &Path, name: &str, text: &str) -> Result<Config> {
    Config::parse(text.trim_start_matches(BOM), &root.join(name))
}

impl File {
    pub(super) fn read(root: &Path) -> Result<Self> {
        let name = FILE_NAMES
            .into_iter()
            .find(|name| root.join(name).is_file())
            .unwrap_or("rasp.toml");
        let path = root.join(name);
        let before = if path.is_file() {
            rasp_write::read_disk_to_string(&path).with_context(|| format!("cannot read {name}"))?
        } else {
            String::new()
        };
        Ok(Self {
            root: root.to_path_buf(),
            name,
            before,
        })
    }

    pub(super) fn config(&self) -> Result<Config> {
        parsed(&self.root, self.name, &self.before)
    }

    pub(super) fn edited(
        &self,
        edit: impl FnOnce(&mut DocumentMut) -> Result<()>,
    ) -> Result<Change> {
        let has_bom = self.before.starts_with(BOM);
        let has_crlf = self.before.contains("\r\n");
        let text = self.before.trim_start_matches(BOM).replace("\r\n", "\n");
        let mut document: DocumentMut = if text.trim_end().is_empty() {
            DocumentMut::new()
        } else {
            format!("{}\n{END}", text.trim_end())
                .parse()
                .with_context(|| format!("invalid {}", self.name))?
        };
        let untouched = document.to_string();
        edit(&mut document)?;
        let edited = document.to_string();
        let after = if edited == untouched {
            self.before.clone()
        } else {
            self.finished(&text, &edited, has_crlf, has_bom)
        };
        let change = Change {
            root: self.root.clone(),
            name: self.name,
            before: self.before.clone(),
            after,
        };
        drop(change.config()?);
        Ok(change)
    }

    fn finished(&self, text: &str, edited: &str, has_crlf: bool, has_bom: bool) -> String {
        let mut after = edited.replace(END, "").trim_end().to_owned();
        if !after.is_empty() {
            after.push('\n');
        } else if !text.trim().is_empty() {
            return String::new();
        }
        let after = if text.is_empty() {
            after.trim_start_matches('\n').to_owned()
        } else {
            after
        };
        let after = crate::agents::setup::keep_formatted(&self.root, self.name, text, after);
        let after = if has_crlf {
            after.replace('\n', "\r\n")
        } else {
            after
        };
        if has_bom {
            format!("{BOM}{after}")
        } else {
            after
        }
    }
}

impl Change {
    pub(super) fn config(&self) -> Result<Config> {
        parsed(&self.root, self.name, &self.after)
            .context("the change does not make a valid rasp.toml; nothing was written")
    }

    pub(super) const fn shown(&self) -> &'static str {
        self.name
    }

    pub(super) fn is_empty(&self) -> bool {
        self.before == self.after
    }

    pub(super) fn diff(&self) -> String {
        crate::fmt::unified_diff(self.name, &self.before, &self.after)
    }

    pub(super) fn write(&self) -> Result<()> {
        if self.is_empty() {
            return Ok(());
        }
        let path = self.root.join(self.name);
        if std::fs::metadata(&path).is_ok_and(|file| file.permissions().readonly()) {
            bail!("{} is read-only; nothing was written", self.name);
        }
        crate::keep::refuse_now([&path])?;
        if self.after.is_empty() && !path.is_symlink() {
            return crate::write::take_away(&path, &self.before)
                .with_context(|| format!("cannot remove {}", self.name));
        }
        let written = if path.exists() {
            crate::write::update(&path, &self.before, &self.after)
        } else {
            crate::write::create_new(&path, &self.after)
        };
        written.with_context(|| format!("cannot write {}", self.name))
    }
}

pub(super) fn leave_at_end(document: &mut DocumentMut, comments: &str) {
    if comments.is_empty() {
        return;
    }
    if let Some(end) = document
        .get_mut(END.trim_matches(['[', ']', '\n']))
        .and_then(Item::as_table_mut)
    {
        let before = end
            .decor()
            .prefix()
            .and_then(|prefix| prefix.as_str())
            .unwrap_or_default()
            .to_owned();
        end.decor_mut().set_prefix(format!("{before}\n{comments}"));
    }
}

pub(super) fn notes_above(table: &Table) -> String {
    let above = table.decor().prefix().and_then(|text| text.as_str());
    above
        .filter(|text| text.contains('#'))
        .unwrap_or_default()
        .to_owned()
}

pub(super) fn put_at_end(document: &mut DocumentMut, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(end) = document
        .get_mut(END.trim_matches(['[', ']', '\n']))
        .and_then(Item::as_table_mut)
    {
        let before = notes_above(end);
        end.decor_mut().set_prefix(format!("{text}{before}"));
    }
}

pub(super) fn comment_lines(text: Option<&toml_edit::RawString>) -> String {
    text.and_then(|text| text.as_str())
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('#'))
        .fold(String::new(), |all, line| all + line + "\n")
}

pub(super) fn expand(item: &mut Item) {
    if let Some(inline) = item.as_inline_table() {
        let comment = comment_lines(inline.decor().suffix());
        let mut table = inline.clone().into_table();
        if !comment.is_empty() {
            table
                .decor_mut()
                .set_suffix(format!(" {}", comment.trim_end()));
            table.set_implicit(false);
        }
        *item = Item::Table(table);
    }
}

pub(super) fn close_up(table: &mut Table, key: &str) {
    if table.get(key).is_some_and(Item::is_table)
        && let Some(mut key) = table.key_mut(key)
    {
        key.leaf_decor_mut().set_suffix("");
    }
}

pub(super) fn table<'a>(
    document: &'a mut DocumentMut,
    key: &str,
    file: &str,
) -> Result<&'a mut Table> {
    let item = document.entry(key).or_insert_with(|| {
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    });
    expand(item);
    close_up(document, key);
    let item = document.get_mut(key).context("the table is gone")?;
    item.as_table_mut()
        .with_context(|| format!("{key} in {file} is not a table"))
}
