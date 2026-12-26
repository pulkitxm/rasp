use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

use super::{Reference, Ruleset};

impl Ruleset {
    #[must_use]
    pub fn of_categories(names: &str) -> Option<Self> {
        let references = names.split(',').map(|name| {
            super::category(name).map(|_| Reference {
                path: name.to_owned(),
                is_direct: true,
                ..Reference::default()
            })
        });
        Some(Self {
            references: references.collect::<Option<_>>()?,
            ..Self::default()
        })
    }

    pub fn parse(xml: &str) -> Option<Self> {
        let mut reader = Reader::from_str(xml);
        let mut ruleset = Self::default();
        let mut open: Vec<String> = Vec::new();
        let mut text = String::new();
        let mut property = None;
        loop {
            match reader.read_event().ok()? {
                Event::Start(tag) => {
                    text.clear();
                    open.push(tag.local_name().as_ref().to_owned());
                    ruleset.open(&open, &tag, &mut property)?;
                }
                Event::Empty(tag) => {
                    open.push(tag.local_name().as_ref().to_owned());
                    ruleset.open(&open, &tag, &mut property)?;
                    text.clear();
                    ruleset.close(&open, &text, &mut property)?;
                    _ = open.pop();
                }
                Event::Text(part) => {
                    let part = part.xml10_content();
                    text.push_str(&part);
                }
                Event::CData(part) => text.push_str(&part),
                Event::GeneralRef(part) => {
                    text.push(match part.as_ref() {
                        "lt" => '<',
                        "gt" => '>',
                        "amp" => '&',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => part.resolve_char_ref().ok()??,
                    });
                }
                Event::End(_) => {
                    ruleset.close(&open, &text, &mut property)?;
                    _ = open.pop();
                    text.clear();
                    if open.is_empty() {
                        return Some(ruleset);
                    }
                }
                Event::Eof => return None,
                _ => {}
            }
        }
    }

    fn open(
        &mut self,
        path: &[String],
        tag: &BytesStart<'_>,
        property: &mut Option<(String, Option<String>)>,
    ) -> Option<()> {
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        match path.as_slice() {
            ["ruleset"]
            | [
                "ruleset",
                "description" | "include-pattern" | "exclude-pattern",
            ] => {}
            ["ruleset", "rule"] => {
                let reference = attribute(tag, "ref");
                self.references.push(Reference {
                    is_custom: reference.is_none() || attribute(tag, "class").is_some(),
                    path: reference.unwrap_or_default().trim().to_owned(),
                    name: attribute(tag, "name"),
                    message: attribute(tag, "message"),
                    ..Reference::default()
                });
            }
            ["ruleset", "rule", "exclude"] => {
                let name = attribute(tag, "name")?;
                self.references.last_mut()?.excludes.push(name);
            }
            [
                "ruleset",
                "rule",
                "priority" | "description" | "example" | "properties",
            ] => {}
            ["ruleset", "rule", "properties", "property"] => {
                *property = Some((attribute(tag, "name")?, attribute(tag, "value")));
            }
            ["ruleset", "rule", "properties", "property", _, ..] => {}
            _ => return None,
        }
        Some(())
    }

    fn close(
        &mut self,
        path: &[String],
        text: &str,
        property: &mut Option<(String, Option<String>)>,
    ) -> Option<()> {
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        match path.as_slice() {
            ["ruleset", "include-pattern"] => self.includes.push(text.trim().to_owned()),
            ["ruleset", "exclude-pattern"] => self.excludes.push(text.trim().to_owned()),
            ["ruleset", "rule", "priority"] => {
                let priority = text
                    .trim()
                    .parse()
                    .ok()
                    .filter(|value| (1..=5).contains(value));
                self.references.last_mut()?.priority = Some(priority?);
            }
            ["ruleset", "rule", "properties", "property", "value"] => {
                if let Some((_, value)) = property {
                    *value = Some(text.trim().to_owned());
                }
            }
            ["ruleset", "rule", "properties", "property"] => {
                if let Some((name, value)) = property.take() {
                    let properties = &mut self.references.last_mut()?.properties;
                    let value = value?;
                    if properties.iter().all(|(known, _)| *known != name) {
                        properties.push((name, value));
                    }
                }
            }
            _ => {}
        }
        Some(())
    }
}

fn attribute(tag: &BytesStart<'_>, name: &str) -> Option<String> {
    let value = tag.try_get_attribute(name).ok()??;
    let value = value.normalized_value(XmlVersion::Implicit1_0).ok()?;
    Some(value.into_owned())
}
