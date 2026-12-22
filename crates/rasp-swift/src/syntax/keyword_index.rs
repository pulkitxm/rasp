use super::Keyword;

const SLOTS: usize = 1024;
const EMPTY: u8 = u8::MAX;

const _: () = assert!(Keyword::ALL.len() < EMPTY as usize);

static SLOT_TO_KEYWORD: [u8; SLOTS] = slot_to_keyword();

const fn first_slot(text: &[u8]) -> usize {
    let length = text.len();
    let first = text[0] as usize;
    let middle = text[length / 2] as usize;
    let last = text[length - 1] as usize;
    (first * 30 + middle * 7 + last * 46 + length) % SLOTS
}

const fn slot_to_keyword() -> [u8; SLOTS] {
    let mut table = [EMPTY; SLOTS];
    let mut index = 0;
    while index < Keyword::ALL.len() {
        let mut slot = first_slot(Keyword::ALL[index].text().as_bytes());
        while table[slot] != EMPTY {
            slot = (slot + 1) % SLOTS;
        }
        table[slot] = index as u8;
        index += 1;
    }
    table
}

pub fn keyword_named(text: &str) -> Option<Keyword> {
    if text.is_empty() {
        return None;
    }
    let mut slot = first_slot(text.as_bytes());
    loop {
        let keyword = *Keyword::ALL.get(usize::from(SLOT_TO_KEYWORD[slot]))?;
        if keyword.text() == text {
            return Some(keyword);
        }
        slot = (slot + 1) % SLOTS;
    }
}
