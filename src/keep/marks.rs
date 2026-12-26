use std::sync::LazyLock;

use aho_corasick::packed::Searcher;

pub(super) const MARKS: &[&str] = &[
    "BEGIN ",
    "begin",
    "ENC[",
    ".eyJ",
    "[[[end]]]",
    "SignedSource<<",
    "end generated code: output=",
    "Begin signature block",
    "http://www.w3.org/2000/09/xmldsig#",
    "\"signatures\"",
    "databaseChangeLog",
    "\n+++ ",
];

static ANY: LazyLock<Option<Searcher>> = LazyLock::new(|| Searcher::new(MARKS));

pub(super) fn may_be_in(text: &str) -> bool {
    ANY.as_ref()
        .is_none_or(|marks| marks.find(text.as_bytes()).is_some())
}
