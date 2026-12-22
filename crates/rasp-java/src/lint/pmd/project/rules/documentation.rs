mod comments;
mod required;

use super::super::super::documentation;
use super::super::Build;

pub(super) const BUILDS: &[(&str, Build)] = &[
    ("CommentContent", comments::content),
    ("CommentRequired", required::required),
    ("CommentSize", comments::size),
    (
        "UncommentedEmptyConstructor",
        documentation::uncommented_constructors,
    ),
];
