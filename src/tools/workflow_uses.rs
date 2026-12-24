use serde::Deserializer;
use serde::de::{DeserializeSeed, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_yaml_ng::Value;

type Place = (usize, usize);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Workflow,
    Action,
}

#[derive(Clone, Copy)]
enum Level {
    Workflow,
    Jobs,
    Job,
    Steps,
    Step,
    Uses(Kind),
}

#[derive(Default)]
struct Seen {
    uses: Vec<(Kind, String)>,
    stop_at: Option<usize>,
}

struct Walk<'seen> {
    level: Level,
    seen: &'seen mut Seen,
}

impl<'de> DeserializeSeed<'de> for Walk<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Walk<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a workflow")
    }

    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }

    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }

    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }

    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<(), E> {
        if let Level::Uses(kind) = self.level {
            if self.seen.stop_at == Some(self.seen.uses.len()) {
                return Err(E::custom("found"));
            }
            self.seen.uses.push((kind, text.to_owned()));
        }
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<(), A::Error> {
        if matches!(self.level, Level::Steps) {
            while items
                .next_element_seed(Walk {
                    level: Level::Step,
                    seen: self.seen,
                })?
                .is_some()
            {}
        } else {
            while items.next_element::<IgnoredAny>()?.is_some() {}
        }
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<(), A::Error> {
        while let Some(key) = entries.next_key::<Value>()? {
            let level = match (self.level, key.as_str()) {
                (Level::Workflow, Some("jobs")) => Level::Jobs,
                (Level::Jobs, _) => Level::Job,
                (Level::Job, Some("steps")) => Level::Steps,
                (Level::Job, Some("uses")) => Level::Uses(Kind::Workflow),
                (Level::Step, Some("uses")) => Level::Uses(Kind::Action),
                _ => {
                    _ = entries.next_value::<IgnoredAny>()?;
                    continue;
                }
            };
            entries.next_value_seed(Walk {
                level,
                seen: self.seen,
            })?;
        }
        Ok(())
    }
}

fn walk(text: &str, seen: &mut Seen) -> Result<(), serde_yaml_ng::Error> {
    Walk {
        level: Level::Workflow,
        seen,
    }
    .deserialize(serde_yaml_ng::Deserializer::from_str(text))
}

fn place(text: &str, index: usize) -> Option<Place> {
    let mut seen = Seen {
        stop_at: Some(index),
        ..Seen::default()
    };
    let found = walk(text, &mut seen).err()?.location()?;
    Some((found.line(), found.column()))
}

pub(super) fn first_same(text: &str, reported: Place) -> Option<Place> {
    let mut seen = Seen::default();
    walk(text, &mut seen).ok()?;
    let indexes: Vec<usize> = (0..seen.uses.len()).collect();
    let at = indexes.partition_point(|index| place(text, *index) < Some(reported));
    if place(text, at)? != reported {
        return None;
    }
    let used = seen
        .uses
        .get(at)
        .filter(|(_, used)| used.starts_with("./"))?;
    place(text, seen.uses.iter().position(|other| other == used)?)
}

#[cfg(test)]
mod tests {
    use super::first_same;

    #[test]
    fn the_same_reference_is_found_however_it_is_written() {
        let text = "on: push\njobs:\n  z:\n    env:\n      uses: ./a.yml\n    steps:\n      - run: |\n          uses: ./a.yml\n  a:\n    uses: ./a.yml # note\n  b:\n    uses: \"./a.yml\"\n  c: {uses: './a.yml'}\n  d:\n    \"uses\" : ./a.yml\t# note\n  e:\n    uses: >-\n      ./a.yml\n  f:\n    uses:\n      ./a.yml\n  g:\n    uses: ./a.yml#b\n";
        for reported in [(10, 11), (12, 11), (13, 13), (15, 14), (17, 11), (21, 7)] {
            assert_eq!(first_same(text, reported), Some((10, 11)), "{reported:?}");
        }
        assert_eq!(first_same(text, (23, 11)), Some((23, 11)));
        assert_eq!(first_same(text, (5, 13)), None);
        assert_eq!(first_same(text, (8, 17)), None);
    }

    #[test]
    fn a_step_and_a_call_with_the_same_text_are_not_the_same() {
        let text = "jobs:\n  a:\n    steps:\n      - uses: ./x\n  b:\n    uses: ./x\n  c:\n    uses: ./x\n  d:\n    steps:\n      - uses: ./x\n";
        assert_eq!(first_same(text, (8, 11)), Some((6, 11)));
        assert_eq!(first_same(text, (11, 15)), Some((4, 15)));
    }

    #[test]
    fn steps_are_read_and_remote_actions_are_left_alone() {
        let text = "jobs:\r\n  é: &j\r\n    steps:\r\n      - uses: actions/checkout@v4\r\n      - 3\r\n      - {name: é, uses: ./x}\r\n      - uses: ./x\r\n      - uses: actions/checkout@v4\r\n";
        assert_eq!(first_same(text, (7, 15)), Some((6, 25)));
        assert_eq!(first_same(text, (8, 15)), None);
        assert_eq!(first_same("jobs: [", (1, 1)), None);
        assert_eq!(first_same("", (1, 1)), None);
    }
}
