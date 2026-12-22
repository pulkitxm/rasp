use std::collections::HashSet;

use super::go::quote;
use super::yaml::{Document, Kind, Node, NodeId, resolve_tag, short_tag};

const MAX_DEPTH: usize = 500;
const FREE_ALIASES: usize = 100;
const FREE_STEPS: usize = 1_000;
const MAX_STEPS: usize = 400_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DecodeError {
    Faults(Vec<(usize, String)>),
    Fatal(String),
}

impl DecodeError {
    fn lines(faults: &[(usize, String)]) -> Vec<String> {
        faults
            .iter()
            .map(|(line, message)| format!("line {line}: {message}"))
            .collect()
    }

    pub(crate) fn describe(&self, separator: &str) -> String {
        match self {
            Self::Fatal(message) => message.clone(),
            Self::Faults(faults) => {
                let mut text = "yaml: unmarshal errors:".to_owned();
                for line in Self::lines(faults) {
                    text.push_str(separator);
                    text.push_str("  ");
                    text.push_str(&line);
                }
                text
            }
        }
    }

    pub(crate) fn describe_shortly(&self) -> String {
        match self {
            Self::Faults(faults) if faults.len() == 1 => Self::lines(faults).join(""),
            _ => self.describe(""),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    Any,
    List,
    Map,
}

impl Shape {
    const fn go_type(self) -> &'static str {
        match self {
            Self::Any => "interface {}",
            Self::List => "[]interface {}",
            Self::Map => "map[string]interface {}",
        }
    }
}

#[derive(Debug)]
pub(crate) struct Decoder<'a> {
    pub(crate) document: &'a Document,
    faults: Vec<(usize, String)>,
    open: HashSet<NodeId>,
    depth: usize,
    steps: usize,
    alias_steps: usize,
    alias_depth: usize,
}

type Fallible<T> = Result<T, DecodeError>;

fn fatal<T>(message: &str) -> Fallible<T> {
    Err(DecodeError::Fatal(format!("yaml: {message}")))
}

fn check_explicit_tag(node: &Node) -> Fallible<()> {
    let tag = node.tag.as_ref();
    if !matches!(
        tag,
        "!!bool" | "!!int" | "!!float" | "!!null" | "!!timestamp"
    ) {
        return Ok(());
    }
    let found = resolve_tag(&node.value);
    if found == tag || (tag == "!!float" && found == "!!int") {
        return Ok(());
    }
    fatal(&format!(
        "cannot decode {found} `{}` as a {tag}",
        node.value
    ))
}

impl<'a> Decoder<'a> {
    pub(crate) fn new(document: &'a Document) -> Self {
        Self {
            document,
            faults: Vec::new(),
            open: HashSet::new(),
            depth: 0,
            steps: 0,
            alias_steps: 0,
            alias_depth: 0,
        }
    }

    pub(crate) fn finish<T>(self, value: T) -> Fallible<T> {
        if self.faults.is_empty() {
            Ok(value)
        } else {
            Err(DecodeError::Faults(self.faults))
        }
    }

    pub(crate) fn fault(&mut self, id: NodeId, message: String) {
        self.faults.push((self.node(id).pos.line, message));
    }

    pub(crate) fn absorb<T>(&mut self, id: NodeId, result: Fallible<T>) -> Option<T> {
        match result {
            Ok(value) => return Some(value),
            Err(DecodeError::Faults(faults)) => self.faults.extend(faults),
            Err(DecodeError::Fatal(message)) => self.fault(id, message),
        }
        None
    }

    pub(crate) fn node(&self, id: NodeId) -> &'a Node {
        self.document.node(id)
    }

    pub(crate) fn resolve(&self, id: NodeId) -> NodeId {
        match self.node(id).kind {
            Kind::Alias(target) => target,
            _ => id,
        }
    }

    fn enter<T>(
        &mut self,
        id: NodeId,
        decode: impl FnOnce(&mut Self, NodeId) -> Fallible<T>,
    ) -> Fallible<T> {
        self.steps += 1;
        if self.alias_depth > 0 {
            self.alias_steps += 1;
        }
        let mostly_aliases = self.alias_steps > FREE_ALIASES
            && self.steps > FREE_STEPS
            && self.alias_steps.saturating_mul(100) > self.steps.saturating_mul(99);
        if mostly_aliases || self.steps > MAX_STEPS || self.depth > MAX_DEPTH {
            return fatal("document contains excessive aliasing");
        }
        let node = self.node(id);
        let Kind::Alias(target) = node.kind else {
            self.depth += 1;
            let decoded = decode(self, id);
            self.depth -= 1;
            return decoded;
        };
        if !self.open.insert(id) {
            return fatal(&format!("anchor '{}' value contains itself", node.value));
        }
        self.alias_depth += 1;
        self.steps += 1;
        self.alias_steps += 1;
        self.depth += 1;
        let decoded = decode(self, target);
        self.depth -= 1;
        self.alias_depth -= 1;
        _ = self.open.remove(&id);
        decoded
    }

    fn mismatch(&mut self, id: NodeId, go_type: &str) {
        let node = self.node(id);
        let tag = short_tag(&node.tag);
        let value = if matches!(tag.as_str(), "!!seq" | "!!map") {
            String::new()
        } else if node.value.len() > 10 {
            let head = node.value.as_bytes().get(..7).unwrap_or_default();
            format!(" `{}...`", String::from_utf8_lossy(head))
        } else {
            format!(" `{}`", node.value)
        };
        self.fault(id, format!("cannot unmarshal {tag}{value} into {go_type}"));
    }

    fn has_unique_keys(&mut self, id: NodeId) -> bool {
        let before = self.faults.len();
        let keys: Vec<NodeId> = self
            .document
            .pairs(id)
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        let mut seen = HashSet::new();
        let unique = keys.iter().all(|key| {
            let key = self.node(*key);
            seen.insert((key.kind.name(), key.value.as_str()))
        });
        if unique {
            return true;
        }
        for (index, first) in keys.iter().enumerate() {
            let first = self.node(*first);
            for second in keys.iter().skip(index + 1) {
                let other = self.node(*second);
                if first.kind.name() == other.kind.name() && first.value == other.value {
                    self.fault(
                        *second,
                        format!(
                            "mapping key {} already defined at line {}",
                            quote(&other.value),
                            first.pos.line
                        ),
                    );
                }
            }
        }
        self.faults.len() == before
    }

    pub(crate) fn string(&mut self, id: NodeId) -> Fallible<Option<String>> {
        self.enter(id, |this, id| {
            let node = this.node(id);
            match node.kind {
                Kind::Scalar if node.is("!!null") => {
                    check_explicit_tag(node)?;
                    return Ok(None);
                }
                Kind::Scalar => {
                    check_explicit_tag(node)?;
                    return Ok(Some(node.value.clone()));
                }
                Kind::Mapping if !this.has_unique_keys(id) => {}
                _ => this.mismatch(id, "string"),
            }
            Ok(None)
        })
    }

    pub(crate) fn text(&mut self, id: NodeId) -> Fallible<String> {
        self.string(id).map(Option::unwrap_or_default)
    }

    pub(crate) fn boolean(&mut self, id: NodeId) -> Fallible<bool> {
        self.enter(id, |this, id| {
            let node = this.node(id);
            if node.kind == Kind::Scalar {
                check_explicit_tag(node)?;
                if node.is("!!null") {
                    return Ok(false);
                }
                if node.is("!!bool") {
                    return Ok(matches!(node.value.as_str(), "true" | "True" | "TRUE"));
                }
                if !matches!(node.tag.as_ref(), "!!int" | "!!float" | "!!timestamp") {
                    match node.value.as_str() {
                        "y" | "Y" | "yes" | "Yes" | "YES" | "on" | "On" | "ON" => return Ok(true),
                        "n" | "N" | "no" | "No" | "NO" | "off" | "Off" | "OFF" => {
                            return Ok(false);
                        }
                        _ => {}
                    }
                }
            } else if node.kind == Kind::Mapping && !this.has_unique_keys(id) {
                return Ok(false);
            }
            this.mismatch(id, "bool");
            Ok(false)
        })
    }

    fn merge_sources(&self, id: NodeId) -> Fallible<Vec<NodeId>> {
        let is_map = |id: NodeId| self.node(self.resolve(id)).kind == Kind::Mapping;
        let sources = if self.node(id).kind == Kind::Sequence {
            self.node(id).content.clone()
        } else {
            vec![id]
        };
        if sources.iter().all(|source| is_map(*source)) {
            Ok(sources)
        } else {
            fatal("map merge requires map or sequence of maps as the value")
        }
    }

    fn collect_entries(
        &mut self,
        id: NodeId,
        go_type: &str,
        merged: &mut Option<HashSet<String>>,
        entries: &mut Vec<(String, NodeId)>,
    ) -> Fallible<()> {
        self.enter(id, |this, id| {
            let node = this.node(id);
            match node.kind {
                Kind::Scalar if node.is("!!null") => return check_explicit_tag(node),
                Kind::Mapping => {}
                Kind::Scalar => {
                    check_explicit_tag(node)?;
                    this.mismatch(id, go_type);
                    return Ok(());
                }
                _ => {
                    this.mismatch(id, go_type);
                    return Ok(());
                }
            }
            if !this.has_unique_keys(id) {
                return Ok(());
            }
            let mut merge = None;
            for (key, value) in this.document.pairs(id) {
                let key_node = this.node(key);
                if key_node.is_scalar() && key_node.value == "<<" && key_node.is("!!merge") {
                    merge = Some(value);
                    continue;
                }
                let Some(name) = this.string(key)? else {
                    continue;
                };
                if let Some(seen) = merged.as_mut()
                    && !seen.insert(name.clone())
                {
                    continue;
                }
                entries.push((name, value));
            }
            let Some(merge) = merge else {
                return Ok(());
            };
            let sources = this.merge_sources(merge)?;
            let mut names = merged
                .take()
                .unwrap_or_else(|| entries.iter().map(|(name, _)| name.clone()).collect());
            for source in sources {
                let mut seen = Some(std::mem::take(&mut names));
                this.collect_entries(source, go_type, &mut seen, entries)?;
                names = seen.unwrap_or_default();
            }
            *merged = Some(names);
            Ok(())
        })
    }

    pub(crate) fn entries(&mut self, id: NodeId, go_type: &str) -> Fallible<Vec<(String, NodeId)>> {
        let mut entries = Vec::new();
        self.collect_entries(id, go_type, &mut None, &mut entries)?;
        Ok(entries)
    }

    pub(crate) fn strings(&mut self, id: NodeId) -> Fallible<Option<Vec<String>>> {
        self.enter(id, |this, id| {
            let node = this.node(id);
            match node.kind {
                Kind::Scalar if node.is("!!null") => return Ok(None),
                Kind::Sequence => {
                    let mut strings = Vec::new();
                    for child in &node.content {
                        strings.extend(this.string(*child)?);
                    }
                    return Ok(Some(strings));
                }
                Kind::Mapping if !this.has_unique_keys(id) => {}
                _ => this.mismatch(id, "[]string"),
            }
            Ok(None)
        })
    }

    pub(crate) fn untyped(&mut self, id: NodeId, shape: Shape) -> Fallible<Option<usize>> {
        self.enter(id, |this, id| {
            let node = this.node(id);
            match (node.kind, shape) {
                (Kind::Scalar, _) => {
                    check_explicit_tag(node)?;
                    if shape != Shape::Any && !node.is("!!null") {
                        this.mismatch(id, shape.go_type());
                    }
                    Ok(None)
                }
                (Kind::Sequence, Shape::Any | Shape::List) => {
                    for child in &node.content {
                        _ = this.untyped(*child, Shape::Any)?;
                    }
                    Ok(Some(node.content.len()))
                }
                (Kind::Mapping, _) => {
                    if !this.has_unique_keys(id) {
                        return Ok(None);
                    }
                    if shape == Shape::List {
                        this.mismatch(id, shape.go_type());
                        return Ok(None);
                    }
                    this.untyped_map(id, shape)
                }
                _ => {
                    this.mismatch(id, shape.go_type());
                    Ok(None)
                }
            }
        })
    }

    fn untyped_map(&mut self, id: NodeId, shape: Shape) -> Fallible<Option<usize>> {
        let pairs = self.document.pairs(id);
        for (key, value) in &pairs {
            let node = self.node(self.resolve(*key));
            if node.is("!!merge") {
                for source in self.merge_sources(*value)? {
                    _ = self.untyped(source, shape)?;
                }
                continue;
            }
            if shape == Shape::Map {
                if self.string(*key)?.is_none() {
                    continue;
                }
            } else {
                _ = self.untyped(*key, Shape::Any)?;
                if !node.is_scalar() {
                    return fatal(&format!(
                        "cannot use a {} as a map key; try decoding into yaml.Node",
                        node.kind.name()
                    ));
                }
            }
            _ = self.untyped(*value, Shape::Any)?;
        }
        Ok(Some(pairs.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::yaml::load;

    fn entries(source: &str) -> Fallible<Vec<(String, String)>> {
        let document = load(source.as_bytes()).unwrap().unwrap();
        let body = *document.node(document.root).content.first().unwrap();
        let mut decoder = Decoder::new(&document);
        let mut found = Vec::new();
        for (name, value) in decoder.entries(body, "actionlint.Thing")? {
            let text = decoder.text(value)?;
            found.push((name, text));
        }
        decoder.finish(found)
    }

    #[test]
    fn faults_read_like_the_reference_decoder() {
        assert_eq!(
            entries("a: 1\nb: [x]\na: 2\n")
                .unwrap_err()
                .describe_shortly(),
            "line 3: mapping key \"a\" already defined at line 1"
        );
        assert_eq!(
            entries("a: [x]\nb: {}\n").unwrap_err().describe_shortly(),
            "yaml: unmarshal errors:  line 1: cannot unmarshal !!seq into string  line 2: cannot unmarshal !!map into string"
        );
        assert_eq!(
            entries("a long scalar\n").unwrap_err().describe_shortly(),
            "line 1: cannot unmarshal !!str `a long ...` into actionlint.Thing"
        );
    }

    #[test]
    fn merges_keep_the_first_value() {
        let found = entries("x: &x {a: 1, b: 2}\n").unwrap_err();
        assert!(matches!(found, DecodeError::Faults(_)));
        let document = load(b"- &x {a: 1, b: 2}\n- {b: 3, <<: *x}\n")
            .unwrap()
            .unwrap();
        let list = *document.node(document.root).content.first().unwrap();
        let second = *document.node(list).content.get(1).unwrap();
        let mut decoder = Decoder::new(&document);
        let names: Vec<String> = decoder
            .entries(second, "actionlint.Thing")
            .unwrap()
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["b", "a"]);
    }

    #[test]
    fn a_self_containing_anchor_is_fatal() {
        let document = load(b"&a [*a]\n").unwrap().unwrap();
        let list = *document.node(document.root).content.first().unwrap();
        let error = Decoder::new(&document)
            .untyped(list, Shape::Any)
            .unwrap_err();
        assert_eq!(
            error.describe("\n"),
            "yaml: anchor 'a' value contains itself"
        );
    }
}
