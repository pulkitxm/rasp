use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

use super::Module;

const NAMES: [&str; 8] = [
    "-//Puppy Crawl//DTD Check Configuration 1.0//EN",
    "-//Puppy Crawl//DTD Check Configuration 1.1//EN",
    "-//Puppy Crawl//DTD Check Configuration 1.2//EN",
    "-//Puppy Crawl//DTD Check Configuration 1.3//EN",
    "-//Checkstyle//DTD Checkstyle Configuration 1.0//EN",
    "-//Checkstyle//DTD Checkstyle Configuration 1.1//EN",
    "-//Checkstyle//DTD Checkstyle Configuration 1.2//EN",
    "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN",
];

impl Module {
    pub fn parse(xml: &str) -> Option<Self> {
        let mut reader = Reader::from_str(xml);
        let mut open: Vec<Self> = Vec::new();
        let mut is_typed = false;
        loop {
            match reader.read_event().ok()? {
                Event::DocType(text) => is_typed = is_known(&text),
                Event::Start(_) | Event::Empty(_) if !is_typed => return None,
                Event::Start(tag) if tag.local_name().as_ref() == "module" => {
                    open.push(Self::named(&tag)?);
                }
                Event::Empty(tag) if tag.local_name().as_ref() == "module" => {
                    let module = Self::named(&tag)?;
                    let Some(parent) = open.last_mut() else {
                        return Some(module);
                    };
                    parent.children.push(module);
                }
                Event::Start(tag) | Event::Empty(tag) => {
                    let parent = open.last_mut()?;
                    match tag.local_name().as_ref() {
                        "property" => {
                            let name = attribute(&tag, "name")?;
                            let value = attribute(&tag, "value")?;
                            let default = attribute(&tag, "default");
                            let value = if value.contains("${") {
                                default.unwrap_or(value)
                            } else {
                                value
                            };
                            parent.properties.push((name, value));
                        }
                        "message" => parent.messages.push(attribute(&tag, "value")?),
                        "metadata" => {}
                        _ => return None,
                    }
                }
                Event::End(tag) if tag.local_name().as_ref() == "module" => {
                    let module = open.pop()?;
                    let Some(parent) = open.last_mut() else {
                        return Some(module);
                    };
                    if !module.is_ignored() {
                        parent.children.push(module);
                    }
                }
                Event::Eof => return None,
                _ => {}
            }
        }
    }

    fn is_ignored(&self) -> bool {
        let mut severities = self
            .properties
            .iter()
            .filter(|(name, _)| name == "severity");
        let only = severities.next().filter(|_| severities.next().is_none());
        only.is_some_and(|(_, value)| value.trim().eq_ignore_ascii_case("ignore"))
    }

    fn named(tag: &BytesStart<'_>) -> Option<Self> {
        Some(Self {
            name: attribute(tag, "name")?,
            ..Self::default()
        })
    }
}

fn is_known(doctype: &str) -> bool {
    let mut words = doctype.split_whitespace();
    let is_public = words.next() == Some("module") && words.next() == Some("PUBLIC");
    let name = doctype.split(['"', '\'']).nth(1).unwrap_or_default();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    is_public && NAMES.contains(&name.as_str())
}

pub(super) fn attribute(tag: &BytesStart<'_>, name: &str) -> Option<String> {
    let value = tag.try_get_attribute(name).ok()??;
    let value = value.normalized_value(XmlVersion::Implicit1_0).ok()?;
    Some(value.into_owned())
}
