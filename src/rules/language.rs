use std::ops::Range;
use std::sync::LazyLock;

use rustc_hash::FxHashMap;

use super::FileCtx;

pub(crate) const FOREIGN: &str = "not fixed: it may not be English";
pub(crate) const THE: &str = "the";
pub(crate) const ENGLISH: &[&str] = &[
    "because", "been", "between", "both", "cannot", "could", "didn't", "does", "doesn't", "don't",
    "each", "every", "how", "into", "isn't", "its", "only", "our", "should", "some", "than",
    "that", "their", "them", "there", "these", "they", "this", "those", "through", "using", "were",
    "what", "whether", "which", "with", "without", "would", "you", "your",
];
pub(crate) const SMALL: &[&str] = &[
    "a", "an", "are", "at", "be", "but", "by", "can", "has", "have", "is", "it", "of", "on", "so",
    "to", "used", "was", "we", "will",
];
pub(crate) const OTHERS: &[&str] = &[
    "ab", "af", "als", "att", "au", "auf", "aus", "aux", "av", "avec", "bei", "bij", "che", "con",
    "cu", "cun", "dan", "dans", "dari", "das", "de", "dei", "del", "della", "dem", "den", "der",
    "des", "det", "di", "du", "een", "ein", "eine", "el", "em", "er", "es", "est", "et", "het",
    "ich", "ik", "il", "ist", "je", "jest", "la", "las", "le", "les", "lo", "los", "met", "maar",
    "mit", "na", "niet", "ne", "nicht", "nie", "nous", "och", "oder", "og", "ou", "para", "pas",
    "por", "pour", "que", "qui", "sie", "som", "su", "sul", "sur", "till", "um", "uma", "un",
    "una", "und", "une", "untuk", "van", "vom", "von", "voor", "vous", "wat", "wir", "yang", "za",
    "ze", "zu", "zum", "zur",
];

#[derive(Clone, Copy)]
enum Language {
    English,
    Other,
}

static WORDS: LazyLock<FxHashMap<&str, Language>> = LazyLock::new(|| {
    let english = [&[THE], ENGLISH, SMALL].into_iter().flatten();
    let others = OTHERS.iter().map(|word| (*word, Language::Other));
    english
        .map(|word| (*word, Language::English))
        .chain(others)
        .collect()
});

#[derive(Default)]
struct Words {
    latin: usize,
    other_letters: usize,
    english: usize,
    foreign: usize,
}

impl Words {
    fn add(&mut self, text: &str) {
        let prose = text.split('`').step_by(2);
        let tokens = prose
            .flat_map(str::split_whitespace)
            .filter(|token| !token.contains("://"));
        for word in tokens.flat_map(|token| token.split(|c: char| !c.is_alphabetic() && c != '\''))
        {
            self.word(word);
        }
    }

    fn word(&mut self, word: &str) {
        let latin = word.chars().filter(|c| is_latin(*c)).count();
        self.latin += latin;
        if !word.is_ascii() {
            self.other_letters += word.chars().count() - latin;
            self.foreign += usize::from(latin == word.chars().count());
            return;
        }
        let is_a_short_name = word.len() > 1 && word.chars().all(|c| c.is_ascii_uppercase());
        if is_a_short_name {
            return;
        }
        match WORDS.get(word.to_ascii_lowercase().as_str()) {
            Some(Language::English) => self.english += 1,
            Some(Language::Other) => self.foreign += 1,
            None => {}
        }
    }

    const fn is_foreign(&self) -> Option<bool> {
        if self.other_letters * 2 > self.latin || self.foreign > self.english {
            Some(true)
        } else if self.english > 0 {
            Some(false)
        } else {
            None
        }
    }
}

const fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '\u{c0}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}')
}

fn paragraph(text: &str, at: usize) -> Range<usize> {
    let is_blank = |line: &str| line.trim().is_empty();
    let before = text.get(..at).unwrap_or("");
    let after = text.get(at..).unwrap_or("");
    let above = before.split_inclusive('\n').rev();
    let taken = above
        .enumerate()
        .take_while(|(back, line)| *back == 0 || !is_blank(line));
    let below = after.split_inclusive('\n');
    let following = below.take_while(|line| !is_blank(line));
    Range {
        start: at - taken.map(|(_, line)| line.len()).sum::<usize>(),
        end: at + following.map(str::len).sum::<usize>(),
    }
}

pub(super) struct Spoken<'c, 't> {
    ctx: &'c FileCtx<'t>,
    comment: Option<(Range<usize>, bool)>,
    paragraph: Option<(Range<usize>, bool)>,
    whole: Option<bool>,
}

impl<'c, 't> Spoken<'c, 't> {
    pub(super) const fn new(ctx: &'c FileCtx<'t>) -> Self {
        Self {
            ctx,
            comment: None,
            paragraph: None,
            whole: None,
        }
    }

    pub(super) fn is_foreign(&mut self, at: usize, comment: Option<Range<usize>>) -> bool {
        let is_comment = comment.is_some();
        let last = if is_comment {
            &self.comment
        } else {
            &self.paragraph
        };
        if let Some((range, is_foreign)) = last
            && range.contains(&at)
        {
            return *is_foreign;
        }
        let range = comment.unwrap_or_else(|| paragraph(self.ctx.text, at));
        let mut words = Words::default();
        words.add(self.ctx.text.get(range.clone()).unwrap_or(""));
        let is_foreign = words.is_foreign().unwrap_or_else(|| self.whole());
        let found = Some((range, is_foreign));
        if is_comment {
            self.comment = found;
        } else {
            self.paragraph = found;
        }
        is_foreign
    }

    fn whole(&mut self) -> bool {
        let ctx = self.ctx;
        *self.whole.get_or_insert_with(|| {
            let mut words = Words::default();
            if ctx.lang.is_code() {
                for comment in &ctx.lexed().comments {
                    words.add(ctx.text.get(comment.start..comment.end).unwrap_or(""));
                }
            } else {
                words.add(ctx.text);
            }
            words.is_foreign() == Some(true)
        })
    }
}
