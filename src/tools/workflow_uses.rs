use std::collections::HashMap;
use std::path::Path;

use serde::Deserializer;
use serde::de::{
    DeserializeSeed, EnumAccess, Error, IgnoredAny, MapAccess, SeqAccess, VariantAccess as _,
    Visitor,
};
use serde_yaml_ng::Value;

type Place = (usize, usize);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Kind {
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

    fn visit_i128<E>(self, _: i128) -> Result<(), E> {
        Ok(())
    }

    fn visit_u128<E>(self, _: u128) -> Result<(), E> {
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

    fn visit_enum<A: EnumAccess<'de>>(self, tagged: A) -> Result<(), A::Error> {
        let (IgnoredAny, value) = tagged.variant()?;
        value.newtype_variant_seed(self)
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
    serde_yaml_ng::Deserializer::from_str(text)
        .next()
        .map_or(Ok(()), |first| {
            Walk {
                level: Level::Workflow,
                seen,
            }
            .deserialize(first)
        })
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

struct Reference {
    kind: Kind,
    first: usize,
    count: usize,
    names: Vec<String>,
}

pub(super) struct Uses<'text> {
    text: &'text str,
    references: Vec<Reference>,
}

impl<'text> Uses<'text> {
    pub(super) fn read(root: &Path, rel: &str, text: &'text str) -> Self {
        let mut seen = Seen::default();
        let uses = walk(text, &mut seen).map_or_else(|_| Vec::new(), |()| seen.uses);
        let project = root.join(rel).ancestors().skip(1).find_map(|folder| {
            (folder.join(".github").join("workflows").is_dir() && folder.join(".git").exists())
                .then(|| folder.to_path_buf())
        });
        let mut known: HashMap<(Kind, String), usize> = HashMap::new();
        let mut references: Vec<Reference> = Vec::new();
        for (index, (kind, value)) in uses.into_iter().enumerate() {
            if !value.starts_with("./") {
                continue;
            }
            let at = *known.entry((kind, value)).or_insert_with_key(|(_, value)| {
                let names = match (kind, &project) {
                    (Kind::Workflow, _) => vec![quoted(value)],
                    (Kind::Action, None) => Vec::new(),
                    (Kind::Action, Some(project)) => {
                        let folder = super::tidy_sources::cleaned(&project.join(value));
                        [
                            folder.join("action.yml"),
                            folder.join("action.yaml"),
                            folder,
                        ]
                        .iter()
                        .map(|path| quoted(&path.to_string_lossy()))
                        .collect()
                    }
                };
                references.push(Reference {
                    kind,
                    first: index,
                    count: 0,
                    names,
                });
                references.len() - 1
            });
            if let Some(reference) = references.get_mut(at) {
                reference.count += 1;
            }
        }
        Self { text, references }
    }

    pub(super) fn first(&self, kind: Kind, message: &str) -> Option<Place> {
        let mut named = self.references.iter().filter(|reference| {
            reference.kind == kind && reference.names.iter().any(|name| message.contains(name))
        });
        let reference = named.next()?;
        if reference.count == 1 || named.next().is_some() {
            return None;
        }
        let mut seen = Seen {
            stop_at: Some(reference.first),
            ..Seen::default()
        };
        let found = walk(self.text, &mut seen).err()?.location()?;
        Some((found.line(), found.column()))
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, Uses};

    fn first(text: &str, message: &str) -> Option<(usize, usize)> {
        let root = std::path::Path::new("project");
        Uses::read(root, ".github/workflows/main.yml", text).first(Kind::Workflow, message)
    }

    #[test]
    fn the_same_reference_is_found_however_it_is_written() {
        let calls = [
            ("    uses: ./a.yml # note\n", 11),
            ("    uses: \"./a.yml\"\n", 11),
            ("    {uses: './a.yml'}\n", 12),
            ("    \"uses\" : ./a.yml\t# note\n", 14),
            ("    uses: >-\n      ./a.yml\n", 11),
        ];
        for (call, column) in calls {
            let text = format!(
                "on: push\njobs:\n  z:\n    env:\n      uses: ./a.yml\n    steps:\n      - uses: ./a.yml\n      - run: |\n          uses: ./a.yml\n  a:\n{call}  b:\n    uses: ./a.yml#b\n  c:\n    uses: ./a.yml\n---\nx: [\n"
            );
            assert_eq!(
                first(&text, "could not read \"./a.yml\": x"),
                Some((11, column)),
                "{call}"
            );
            assert_eq!(first(&text, "could not read \"./a.yml#b\": x"), None);
            assert_eq!(first(&text, "could not read \"./b.yml\": x"), None);
        }
    }

    #[test]
    fn aliases_and_broken_text_are_no_trouble() {
        let text = "jobs:\n  a:\n    steps: &s\n      - uses: ./x\n      - 3\n      - !x 1\n      - !y {uses: ./x}\n      - 99999999999999999999999\n      - 999999999999999999999999999999999999999999999\n  b:\n    uses: ./b.yml\n  c:\n    steps: *s\n  d:\n    uses: ./b.yml\n";
        assert_eq!(first(text, "\"./b.yml\""), Some((11, 11)));
        assert_eq!(first("jobs: [", "\"./b.yml\""), None);
        assert_eq!(first("", "\"./b.yml\""), None);
    }
}
