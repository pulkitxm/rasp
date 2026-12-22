use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

use super::Module;

impl Module {
    pub fn parse(xml: &str) -> Option<Self> {
        let mut reader = Reader::from_str(xml);
        let mut open: Vec<Self> = Vec::new();
        loop {
            match reader.read_event().ok()? {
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
                    parent.children.push(module);
                }
                Event::Eof => return None,
                _ => {}
            }
        }
    }

    fn named(tag: &BytesStart<'_>) -> Option<Self> {
        Some(Self {
            name: attribute(tag, "name")?,
            ..Self::default()
        })
    }
}

pub(super) fn attribute(tag: &BytesStart<'_>, name: &str) -> Option<String> {
    let value = tag.try_get_attribute(name).ok()??;
    let value = value.normalized_value(XmlVersion::Implicit1_0).ok()?;
    Some(value.into_owned())
}
