use super::flow::plain;
use super::words::{leading_text, literal};
use crate::ast::Word;

pub(super) const READ_FLAGS: &str = "ers";
pub(super) const READ_VALUES: &str = "ainNptu";

pub(super) struct Options<'a> {
    pub(super) flags: Vec<(char, Option<&'a Word>)>,
    pub(super) others: Vec<&'a Word>,
}

pub(super) fn options<'a>(
    args: impl IntoIterator<Item = &'a Word>,
    plain_flags: &str,
    valued: &str,
) -> Option<Options<'a>> {
    let mut found = Options {
        flags: Vec::new(),
        others: Vec::new(),
    };
    let mut args = args.into_iter();
    while let Some(word) = args.next() {
        let text = literal(word).map_or_else(|| leading_text(word) + "\0", String::from);
        if text == "--" {
            found.others.extend(args);
            return Some(found);
        }
        let Some(flags) = text.strip_prefix('-').filter(|flags| !flags.is_empty()) else {
            found.others.push(word);
            continue;
        };
        let mut flags = flags.chars();
        while let Some(flag) = flags.next() {
            if valued.contains(flag) {
                let inline = flags.next().is_some();
                let value = if inline { None } else { Some(args.next()?) };
                found.flags.push((flag, value));
                break;
            }
            if !plain_flags.contains(flag) {
                return None;
            }
            found.flags.push((flag, None));
        }
    }
    Some(found)
}

pub(super) fn read_names<'a>(
    args: impl IntoIterator<Item = &'a Word, IntoIter: Clone + DoubleEndedIterator>,
) -> Vec<(&'a Word, &'a str, bool)> {
    let args = args.into_iter();
    let named = |words: Vec<&'a Word>, array| {
        let named = words.into_iter();
        named
            .filter_map(|word| Some((word, plain(word)?, array)))
            .collect()
    };
    if let Some(options) = options(args.clone(), READ_FLAGS, READ_VALUES) {
        match options.flags.iter().find(|(flag, _)| *flag == 'a') {
            Some((_, Some(name))) if plain(name).is_some() => return named(vec![*name], true),
            Some(_) => {}
            None => return named(options.others, false),
        }
    }
    let last = args
        .rev()
        .take_while(|word| literal(word).is_some_and(|text| !text.starts_with('-')));
    named(last.collect(), false)
}
