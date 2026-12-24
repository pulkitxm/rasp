use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::str::Chars;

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

struct Use {
    kind: Kind,
    value: String,
    place: Option<Place>,
}

struct Walk<'seen> {
    level: Level,
    seen: &'seen mut Vec<Use>,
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
        let Level::Uses(kind) = self.level else {
            return Ok(());
        };
        self.seen.push(Use {
            kind,
            value: text.to_owned(),
            place: None,
        });
        Err(E::custom("seen"))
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
            let before = self.seen.len();
            let walked = entries.next_value_seed(Walk {
                level,
                seen: self.seen,
            });
            let added = self.seen.len() > before;
            if let Err(error) = walked {
                match self.seen.last_mut() {
                    Some(last) if matches!(level, Level::Uses(_)) && added => {
                        last.place = place_in(&error.to_string());
                    }
                    _ => return Err(error),
                }
            }
        }
        Ok(())
    }
}

fn place_in(error: &str) -> Option<Place> {
    let (_, place) = error.rsplit_once(" at line ")?;
    let (line, column) = place.split_once(" column ")?;
    Some((line.parse().ok()?, column.parse().ok()?))
}

fn walk(text: &str) -> Vec<Use> {
    let mut seen = Vec::new();
    let walked = serde_yaml_ng::Deserializer::from_str(text)
        .next()
        .map(|first| {
            Walk {
                level: Level::Workflow,
                seen: &mut seen,
            }
            .deserialize(first)
        });
    match walked {
        Some(Ok(())) => seen,
        _ => Vec::new(),
    }
}

fn escaped(chars: &mut Chars<'_>) -> Option<char> {
    let digits = match chars.next()? {
        'a' => return Some('\u{7}'),
        'b' => return Some('\u{8}'),
        'f' => return Some('\u{c}'),
        'n' => return Some('\n'),
        'r' => return Some('\r'),
        't' => return Some('\t'),
        'v' => return Some('\u{b}'),
        'x' => 2,
        'u' => 4,
        'U' => 8,
        other => return Some(other),
    };
    let code = (0..digits).try_fold(0, |code, _| Some(code * 16 + chars.next()?.to_digit(16)?))?;
    char::from_u32(code)
}

pub(super) fn quotes(message: &str) -> impl Iterator<Item = String> {
    let mut chars = message.chars();
    std::iter::from_fn(move || {
        _ = chars.find(|c| *c == '"')?;
        let mut quote = String::new();
        loop {
            match chars.next()? {
                '"' => return Some(quote),
                '\\' => quote.push(escaped(&mut chars)?),
                c => quote.push(c),
            }
        }
    })
}

fn project_of(root: &Path, rel: &str) -> Option<PathBuf> {
    let file = root.join(rel);
    let project = file.ancestors().skip(1).find(|folder| {
        folder.join(".github").join("workflows").is_dir() && folder.join(".git").exists()
    })?;
    Some(dunce::simplified(project).to_path_buf())
}

pub(super) struct Uses {
    places_of: HashMap<(Kind, String), Vec<Place>>,
    moved: HashMap<(Kind, String), usize>,
}

impl Uses {
    pub(super) fn read(root: &Path, rel: &str, text: &str) -> Self {
        let project = project_of(root, rel);
        let mut known = HashSet::new();
        let mut places_of: HashMap<(Kind, String), Vec<Place>> = HashMap::new();
        for Use { kind, value, place } in walk(text) {
            let Some(place) = place.filter(|_| value.starts_with("./")) else {
                continue;
            };
            if !known.insert((kind, value.clone())) {
                continue;
            }
            let names = match (kind, &project) {
                (Kind::Workflow, _) => vec![value],
                (Kind::Action, None) => Vec::new(),
                (Kind::Action, Some(project)) => {
                    let folder = super::tidy_sources::cleaned(&project.join(value));
                    let file = |name| folder.join(name);
                    [file("action.yml"), file("action.yaml"), folder.clone()]
                        .iter()
                        .map(|path| path.to_string_lossy().into_owned())
                        .collect()
                }
            };
            for name in names {
                places_of.entry((kind, name)).or_default().push(place);
            }
        }
        Self {
            places_of,
            moved: HashMap::new(),
        }
    }

    pub(super) fn first(&mut self, kind: Kind, message: &str) -> Option<Place> {
        let places = quotes(message).find_map(|name| self.places_of.get(&(kind, name)))?;
        let moved = self.moved.entry((kind, message.to_owned())).or_default();
        let place = places.get(*moved).copied();
        *moved += 1;
        place
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, Uses, quotes};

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
            assert_eq!(
                first(&text, "could not read \"./a.yml#b\": x").map(|(_, column)| column),
                Some(11)
            );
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

    #[test]
    fn quoted_names_are_split_as_go_writes_them() {
        let message = r#"name "a \"b\" \\" is at "C:\\x y\u3000\x7f\U000e0001\t" and "open"#;
        let found: Vec<String> = quotes(message).collect();
        assert_eq!(found, ["a \"b\" \\", "C:\\x y\u{3000}\u{7f}\u{e0001}\t"]);
    }
}
