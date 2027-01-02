use biome_rowan::{Language, SyntaxElement, SyntaxNode, SyntaxSlot, SyntaxSlots};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edited {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) text: String,
}

fn is_shared<L: Language>((old, new): &(SyntaxSlot<L>, SyntaxSlot<L>)) -> bool {
    match (old, new) {
        (SyntaxSlot::Node(old), SyntaxSlot::Node(new)) => old.key() == new.key(),
        (SyntaxSlot::Token(old), SyntaxSlot::Token(new)) => old.key() == new.key(),
        (SyntaxSlot::Empty { .. }, SyntaxSlot::Empty { .. }) => true,
        _ => false,
    }
}

fn is_shared_elsewhere<L: Language>((old, new): (SyntaxSlot<L>, SyntaxSlot<L>)) -> bool {
    let loose = |slot: SyntaxSlot<L>| slot.into_syntax_element().map(SyntaxElement::detach);
    loose(old).map(|old| old.key()) == loose(new).map(|new| new.key())
}

fn range<L: Language>(slot: &SyntaxSlot<L>) -> Option<(usize, usize)> {
    let range = match slot {
        SyntaxSlot::Node(node) => node.text_range_with_trivia(),
        SyntaxSlot::Token(token) => token.text_range(),
        SyntaxSlot::Empty { .. } => return None,
    };
    Some((range.start().into(), range.end().into()))
}

impl Edited {
    pub(crate) fn whole(before: &str, after: String) -> Self {
        Self {
            start: 0,
            end: before.len(),
            text: after,
        }
    }

    pub(crate) fn between<L: Language>(
        text: &str,
        before: &SyntaxNode<L>,
        after: &SyntaxNode<L>,
    ) -> Self {
        let all = before.text_range_with_trivia();
        if usize::from(all.start()) != 0 || usize::from(all.end()) != text.len() {
            return Self::whole(text, after.to_string());
        }
        let (mut before, mut after) = (before.clone(), after.clone());
        loop {
            let (old, new) = (before.slots(), after.slots());
            let first = old.clone().zip(new.clone()).take_while(is_shared).count();
            let rest = old.len().min(new.len()) - first;
            let last = old
                .clone()
                .rev()
                .zip(new.clone().rev())
                .take(rest)
                .map(is_shared_elsewhere)
                .take_while(|is_shared| *is_shared)
                .count();
            let changed = |slots: SyntaxSlots<L>| {
                let count = slots.len() - first - last;
                slots.skip(first).take(count).collect::<Vec<_>>()
            };
            let (gone, come) = (changed(old.clone()), changed(new));
            if let ([SyntaxSlot::Node(gone)], [SyntaxSlot::Node(come)]) =
                (gone.as_slice(), come.as_slice())
            {
                (before, after) = (gone.clone(), come.clone());
                continue;
            }
            let start = old
                .rev()
                .skip(before.slots().len() - first)
                .find_map(|slot| range(&slot))
                .map_or_else(
                    || before.text_range_with_trivia().start().into(),
                    |(_, end)| end,
                );
            return Self {
                start,
                end: gone
                    .iter()
                    .filter_map(range)
                    .next_back()
                    .map_or(start, |(_, end)| end),
                text: come
                    .into_iter()
                    .filter_map(SyntaxSlot::into_syntax_element)
                    .map(|element| element.to_string())
                    .collect(),
            };
        }
    }

    pub(crate) fn smallest(self, before: &str) -> Option<Self> {
        let same = |(a, b): &(char, char)| a == b;
        let length = |pairs: &mut dyn Iterator<Item = (char, char)>| -> usize {
            pairs.take_while(same).map(|(a, _)| a.len_utf8()).sum()
        };
        let (from_start, tail) = (before.get(self.start..)?, before.get(self.end..)?);
        let new = self.text.chars().chain(tail.chars());
        let skipped = length(&mut from_start.chars().zip(new));
        let old_rest = from_start.len() - skipped;
        let new_rest = self.text.len() + tail.len() - skipped;
        let kept = if tail.len() > old_rest.min(new_rest) {
            old_rest.min(new_rest)
        } else {
            let old = from_start.get(skipped..from_start.len() - tail.len())?;
            let new = self.text.get(skipped..)?;
            tail.len() + length(&mut old.chars().rev().zip(new.chars().rev()))
        };
        let new_end = skipped + new_rest - kept;
        let text = match new_end.checked_sub(self.text.len()) {
            Some(more) => (self.text + tail.get(..more)?).get(skipped..)?.to_owned(),
            None => self.text.get(skipped..new_end)?.to_owned(),
        };
        let start = self.start + skipped;
        let end = start + old_rest - kept;
        (start != end || !text.is_empty()).then_some(Self { start, end, text })
    }
}

#[cfg(test)]
mod tests {
    use super::Edited;

    const TEXTS: [&str; 9] = [
        "", "a", "b", "aa", "ab", "\u{e9}", "\u{e8}a", "aba", "b\u{e9}b",
    ];

    fn assert_smallest(head: &str, old: &str, tail: &str, new: &str) {
        let before = format!("{head}{old}{tail}");
        let after = format!("{head}{new}{tail}");
        let edited = Edited {
            start: head.len(),
            end: head.len() + old.len(),
            text: new.to_owned(),
        };
        let found = edited.smallest(&before);
        assert_eq!(
            found,
            Edited::whole(&before, after.clone()).smallest(&before),
            "{before} to {after}"
        );
        let mut changed = before;
        if let Some(found) = found {
            changed.replace_range(found.start..found.end, &found.text);
        }
        assert_eq!(changed, after);
    }

    #[test]
    fn a_change_is_as_small_in_its_place_as_in_the_whole_text() {
        let pairs = || {
            TEXTS
                .into_iter()
                .flat_map(|first| TEXTS.map(|second| (first, second)))
        };
        for (head, tail) in pairs() {
            for (old, new) in pairs() {
                assert_smallest(head, old, tail, new);
            }
        }
    }
}
