use super::Keyword;

const SLOTS: usize = 1024;

static SLOT_TO_KEYWORD: [Option<Keyword>; SLOTS] = slot_to_keyword();

const fn first_slot(text: &[u8]) -> Option<usize> {
    let length = text.len();
    let ([first, ..], [.., last]) = (text, text) else {
        return None;
    };
    let Some((_, [middle, ..])) = text.split_at_checked(length >> 1) else {
        return None;
    };
    Some((*first as usize * 30 + *middle as usize * 7 + *last as usize * 46 + length) % SLOTS)
}

const fn slot_to_keyword() -> [Option<Keyword>; SLOTS] {
    let mut table = [None; SLOTS];
    let mut keywords = Keyword::ALL;
    while let Some((keyword, rest)) = keywords.split_first() {
        let mut next = first_slot(keyword.text().as_bytes());
        while let Some(slot) = next {
            next = None;
            if let Some((_, [entry, ..])) = table.split_at_mut_checked(slot) {
                if entry.is_none() {
                    *entry = Some(*keyword);
                } else {
                    next = Some((slot + 1) % SLOTS);
                }
            }
        }
        keywords = rest;
    }
    table
}

pub fn keyword_named(text: &str) -> Option<Keyword> {
    let mut slot = first_slot(text.as_bytes())?;
    loop {
        let keyword = (*SLOT_TO_KEYWORD.get(slot)?)?;
        if keyword.text() == text {
            return Some(keyword);
        }
        slot = (slot + 1) % SLOTS;
    }
}
