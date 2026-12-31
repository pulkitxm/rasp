use serde::{Deserialize, Serialize};

use super::Severity;
use crate::text::Text;

type Row = ([u32; 3], [u32; 4], u8);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(try_from = "Unproven")]
pub(crate) struct Rows {
    texts: Vec<Text>,
    rows: Vec<Row>,
}

#[derive(Deserialize)]
struct Unproven {
    texts: Vec<Text>,
    rows: Vec<Row>,
}

impl TryFrom<Unproven> for Rows {
    type Error = &'static str;

    fn try_from(Unproven { texts, rows }: Unproven) -> Result<Self, Self::Error> {
        let is_known = |number: &u32| large(*number) < texts.len();
        if rows.iter().all(|(words, ..)| words.iter().all(is_known)) {
            Ok(Self { texts, rows })
        } else {
            Err("a finding names a text that is not there")
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Told {
    pub(crate) rule: Text,
    pub(crate) path: Text,
    pub(crate) message: Text,
    pub(crate) severity: Severity,
    pub(crate) start: (usize, usize),
    pub(crate) end: (usize, usize),
    pub(crate) fixable: bool,
    pub(crate) unsafe_fix: bool,
}

const LENGTH: usize = 2;
const ROW: usize = 16;
const LEAST: usize = 64;
const MOST: usize = 4096;
const FIXABLE: u8 = 4;
const UNSAFE_FIX: u8 = 8;

const fn number_of(severity: Severity) -> u8 {
    match severity {
        Severity::Off => 0,
        Severity::Warn => 1,
        Severity::Error => 2,
    }
}

const fn severity_of(signs: u8) -> Severity {
    match signs % FIXABLE {
        0 => Severity::Off,
        1 => Severity::Warn,
        _ => Severity::Error,
    }
}

fn small(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

fn large(number: u32) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX)
}

impl FromIterator<Told> for Rows {
    fn from_iter<I: IntoIterator<Item = Told>>(found: I) -> Self {
        let found = found.into_iter();
        let mut recent = vec![None; found.size_hint().0.clamp(LEAST, MOST)];
        let mut texts: Vec<Text> = Vec::new();
        let mut number = |text: Text| {
            let place = text.place(recent.len());
            let place = recent.get_mut(place);
            let known = place.as_ref().and_then(|place| **place);
            if let Some(known) = known.filter(|known| texts.get(large(*known)) == Some(&text)) {
                return known;
            }
            let number = small(texts.len());
            texts.push(text);
            if let Some(place) = place {
                *place = Some(number);
            }
            number
        };
        let rows = found
            .map(|told| {
                let words = [told.rule, told.path, told.message].map(&mut number);
                let place = [told.start.0, told.start.1, told.end.0, told.end.1].map(small);
                let fixable = if told.fixable { FIXABLE } else { 0 };
                let unsafe_fix = if told.unsafe_fix { UNSAFE_FIX } else { 0 };
                let signs = number_of(told.severity) + fixable + unsafe_fix;
                (words, place, signs)
            })
            .collect();
        Self { texts, rows }
    }
}

impl Rows {
    pub(crate) const fn len(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn size(&self) -> usize {
        let texts = self.texts.iter().map(|text| text.len() + LENGTH);
        texts.sum::<usize>() + self.rows.len() * ROW
    }

    pub(crate) fn read(&self) -> impl Iterator<Item = Told> + '_ {
        let text = |number: u32| self.texts.get(large(number)).cloned();
        self.rows
            .iter()
            .filter_map(move |([rule, path, message], place, signs)| {
                let [line, column, end_line, end_column] = place.map(large);
                Some(Told {
                    rule: text(*rule)?,
                    path: text(*path)?,
                    message: text(*message)?,
                    severity: severity_of(*signs),
                    start: (line, column),
                    end: (end_line, end_column),
                    fixable: signs & FIXABLE != 0,
                    unsafe_fix: signs & UNSAFE_FIX != 0,
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{Rows, Told};
    use crate::diagnostic::Severity;

    fn told(line: usize, severity: Severity, fixable: bool) -> Told {
        Told {
            rule: "govet/printf".into(),
            path: "a/b.go".into(),
            message: format!("message {}", line % 2).into(),
            severity,
            start: (line, 2),
            end: (line + 1, 4),
            fixable,
            unsafe_fix: fixable && line.is_multiple_of(2),
        }
    }

    #[test]
    fn rows_hold_each_text_once_and_give_every_finding_back() {
        let severities = [Severity::Off, Severity::Warn, Severity::Error];
        let all: Vec<Told> = (0..12)
            .map(|line| told(line, severities[line % 3], line % 5 == 0))
            .collect();
        let rows: Rows = all.iter().cloned().collect();
        assert_eq!(rows.texts.len(), 4);
        let json = serde_json::to_string(&rows).unwrap();
        let bytes = postcard::to_stdvec(&rows).unwrap();
        for read in [
            serde_json::from_str::<Rows>(&json).unwrap(),
            postcard::from_bytes(&bytes).unwrap(),
        ] {
            assert_eq!(
                format!("{:?}", read.read().collect::<Vec<_>>()),
                format!("{all:?}")
            );
        }
    }

    #[test]
    fn rows_that_name_no_text_are_refused() {
        let read = |message| {
            let row = format!("[[0,0,{message}],[1,1,1,1],2]");
            serde_json::from_str::<Rows>(&format!(r#"{{"texts":["a"],"rows":[{row}]}}"#))
        };
        assert_eq!(read(0).unwrap().read().count(), 1);
        assert_eq!(
            read(1).unwrap_err().to_string(),
            "a finding names a text that is not there"
        );
    }
}
