use std::collections::HashMap;
use std::io::Read as _;
use std::sync::OnceLock;

use flate2::read::ZlibDecoder;

static PACKED: &[u8] = include_bytes!("../../../../data/classes.bin");
static TABLE: OnceLock<Table> = OnceLock::new();

#[derive(Debug)]
struct Table {
    packages: HashMap<Box<str>, Package>,
}

#[derive(Debug)]
struct Package {
    path: Box<str>,
    packed: &'static [u8],
    size: usize,
    text: OnceLock<String>,
    classes: OnceLock<HashMap<&'static str, Entry>>,
}

#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub package: &'static str,
    pub nested: &'static str,
    pub flags: u32,
    pub header: &'static str,
    pub members: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct Member {
    pub kind: u8,
    pub name: &'static str,
    pub flags: u32,
    pub rest: &'static str,
}

fn inflate(packed: &[u8], size: usize) -> String {
    let mut text = String::with_capacity(size);
    ZlibDecoder::new(packed)
        .read_to_string(&mut text)
        .map_or_default(|_| text)
}

fn load() -> Table {
    let (length, rest) = PACKED.split_at_checked(4).unwrap_or_default();
    let length = length
        .iter()
        .rev()
        .fold(0_usize, |sum, byte| sum << 8 | usize::from(*byte));
    let (index, mut rest) = rest.split_at_checked(length).unwrap_or_default();
    let mut packages = HashMap::new();
    for line in inflate(index, 1 << 14).lines() {
        let mut words = line.split(' ');
        let path: Box<str> = words.next().unwrap_or_default().into();
        let mut number = || words.next().and_then(|word| word.parse().ok()).unwrap_or(0);
        let (packed, size) = (number(), number());
        let (packed, after) = rest.split_at_checked(packed).unwrap_or_default();
        rest = after;
        drop(packages.insert(
            path.clone(),
            Package {
                path,
                packed,
                size,
                text: OnceLock::new(),
                classes: OnceLock::new(),
            },
        ));
    }
    Table { packages }
}

impl Package {
    fn index(&'static self) -> HashMap<&'static str, Entry> {
        let text = self
            .text
            .get_or_init(|| inflate(self.packed, self.size))
            .as_str();
        let mut classes = HashMap::new();
        let mut rest = text.strip_prefix('C').unwrap_or_default();
        while !rest.is_empty() {
            let (class, after) = rest.split_once("\nC").unwrap_or((rest, ""));
            rest = after;
            let (header, members) = class.split_once('\n').unwrap_or((class, ""));
            let (nested, header) = header.split_once(' ').unwrap_or((header, ""));
            let (flags, header) = header.split_once(' ').unwrap_or((header, ""));
            let entry = Entry {
                package: &self.path,
                nested,
                flags: hex(flags),
                header,
                members,
            };
            _ = classes.insert(nested, entry);
        }
        classes
    }
}

fn hex(text: &str) -> u32 {
    u32::from_str_radix(text, 16).unwrap_or(0)
}

impl Entry {
    pub fn members(&self) -> impl Iterator<Item = Member> + use<> {
        self.members.lines().map(|line| {
            let (kind, line) = line.split_at_checked(1).unwrap_or_default();
            let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
            let (flags, rest) = rest.split_once(' ').unwrap_or((rest, ""));
            Member {
                kind: kind.bytes().next().unwrap_or(b' '),
                name,
                flags: hex(flags),
                rest,
            }
        })
    }

    pub fn nested_classes(&self) -> impl Iterator<Item = Self> + use<> {
        let nested = self.nested;
        let mut found: Vec<Self> = package(self.package)
            .into_iter()
            .flat_map(HashMap::values)
            .filter(|other| {
                other
                    .nested
                    .strip_prefix(nested)
                    .and_then(|rest| rest.strip_prefix('.'))
                    .is_some_and(|rest| !rest.contains('.'))
            })
            .copied()
            .collect();
        found.sort_unstable_by_key(|other| other.nested);
        found.into_iter()
    }
}

fn package(path: &str) -> Option<&'static HashMap<&'static str, Entry>> {
    let package = TABLE.get_or_init(load).packages.get(path)?;
    Some(package.classes.get_or_init(|| package.index()))
}

#[must_use]
pub fn find(path: &str) -> Option<Entry> {
    let (owner, name) = path.rsplit_once('/').unwrap_or(("", path));
    let classes = package(owner)?;
    if name.contains('$') {
        return classes.get(name.replace('$', ".").as_str()).copied();
    }
    classes.get(name).filter(|_| !name.contains('.')).copied()
}

#[cfg(test)]
mod tests {
    use super::find;

    #[test]
    fn finds_classes_and_members() {
        let entry = find("java/util/Map$Entry").unwrap();
        assert_eq!(entry.nested, "Map.Entry");
        assert!(entry.header.starts_with("<K:Ljava/lang/Object;V:"));
        assert!(entry.members().any(|member| member.name == "getKey"));
        let map = find("java/util/Map").unwrap();
        let nested: Vec<_> = map.nested_classes().map(|class| class.nested).collect();
        assert_eq!(nested, ["Map.Entry"]);
        assert!(find("java/util/Missing").is_none());
        assert!(find("missing/Missing").is_none());
        assert!(find("com/google/common/collect/ImmutableList").is_some());
    }
}
