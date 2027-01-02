use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use regex::bytes::Regex;

use super::checkstyle_config::Prepared;
use super::java::{CHECKSTYLE, Engine, Group, JavaLint, QUICKSTART, pmd_tool};
use super::jvm::{JVM_OPTIONS, java_locale};
use super::managed::Tool;
use super::tool_key::{Key, stamp};

const CHECKSTYLE_FILES: [&str; 3] = ["file", "headerFile", "headerFiles"];

const CHECKSTYLE_DEFAULTS: [&str; 2] = [
    "checkstyle-suppressions.xml",
    "checkstyle-xpath-suppressions.xml",
];

const PMD_FOLDERS: [&str; 2] = ["category", "rulesets"];

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static READS_MORE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)<!ENTITY|&#|\x00|",
        r"\b(?:doc|doc-available|document|collection|uri-collection|json-doc|transform|",
        r"unparsed-text[\w-]*|environment-variable|available-environment-variables|",
        r"current-[\w-]+|system-property|random-number-generator|load-xquery-module|",
        r"function-lookup)\s*(?:[(#]|<!--|\]\]>)",
    ))
    .expect("the pattern of inputs that cannot be followed compiles")
});

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static DOCTYPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i-u)<!DOCTYPE(?-i:(\s+(?:",
        r#"module\s+PUBLIC\s+"-//(?:Checkstyle//DTD Checkstyle|Puppy Crawl//DTD Check)"#,
        r" Configuration 1\.[0-3]|",
        r#"suppressions\s+PUBLIC\s+"-//(?:Checkstyle//DTD (?:SuppressionFilter Configuration 1\.[0-2]|"#,
        r"SuppressionXpathFilter (?:Experimental )?Configuration 1\.[12])|",
        r"Puppy Crawl//DTD Suppressions (?:1\.[0-2]|Xpath (?:Experimental )?1\.[12]))|",
        r#"import-control\s+PUBLIC\s+"-//(?:Checkstyle//DTD ImportControl Configuration|"#,
        r"Puppy Crawl//DTD Import Control) 1\.[0-5]",
        r#")//EN"\s+"https?://[^"]*"\s*>))?"#,
    ))
    .expect("the pattern of known document types compiles")
});

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static PLAIN_FLAG: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(concat!(
        r"^(?:-X(?:ms|mx|mn|ss)\d+[kKmMgG]?|-XX:[+-]\w+|-XX:\w+=[\d.]+[kKmMgG]?|",
        r"-D(?:https?\.|ftp\.|socks|java\.net\.|javax\.net\.|jdk\.http\.|java\.awt\.headless=|",
        r"file\.encoding=|stdout\.encoding=|stderr\.encoding=|sun\.\w+\.encoding=|",
        r"user\.(?:language|country|timezone)=)[^\x22']*)$",
    ))
    .expect("the pattern of Java flags that name no input compiles")
});

pub(super) fn key(root: &Path, options: &JavaLint, groups: &[Group]) -> Option<Key> {
    let is_official = !groups.is_empty() && groups.iter().all(Group::is_official);
    if !is_official || std::env::var_os("CLASSPATH").is_some() {
        return None;
    }
    let mut key = Key::new(format!("{options:?}"));
    for name in JVM_OPTIONS.into_iter().chain(["OPENJ9_JAVA_OPTIONS"]) {
        if let Some(value) = std::env::var_os(name) {
            let value = value.into_string().ok()?;
            if !value
                .split_whitespace()
                .all(|flag| PLAIN_FLAG.is_match(flag))
            {
                return None;
            }
            key.part(Some(format!("{name}={value}")))?;
        }
    }
    if !cfg!(target_os = "linux") {
        key.part(java_locale())?;
    }
    for group in groups {
        key.part(Some(format!("{:?} {:?}", group.build, group.chosen.lowest)))?;
        if groups.len() > 1 {
            key.part(Some(format!("{:?}", group.files)))?;
        }
        add_rules(&mut key, root, options.engine, &group.chosen.prepared)?;
    }
    Some(key)
}

fn add_rules(key: &mut Key, root: &Path, engine: Engine, rules: &Prepared) -> Option<()> {
    key.part(Some(rules.source.display().to_string()))?;
    if Path::new(&rules.config) != rules.source {
        key.part(rasp_write::read_to_string(Path::new(&rules.config)).ok())?;
    }
    match engine {
        Engine::Checkstyle => {
            key.tool(&CHECKSTYLE)?;
            let reads = checkstyle_reads(root, rules)?;
            key.files(reads.files);
            if reads.packages {
                key.depends_on_every_file();
            }
        }
        Engine::Pmd => {
            let tool = pmd_tool(root, rules);
            key.tool(tool)?;
            key.part(Some(pmd_libraries(tool)?))?;
            for name in PMD_FOLDERS {
                key.watch(root.join(name));
            }
            key.files(pmd_reads(root, &rules.source)?);
        }
    }
    for property in &rules.properties {
        key.part(Some(property.clone()))?;
        key.files(property.split_once('=').map(|(_, path)| path.into()));
    }
    Some(())
}

pub(super) fn reads_more(path: &Path, bytes: &[u8]) -> bool {
    let is_source = path
        .extension()
        .is_some_and(|extension| extension == "java" || extension == "html");
    !is_source
        && (std::str::from_utf8(bytes).is_err()
            || bytes.contains(&b'<') && (READS_MORE.is_match(bytes) || has_unknown_doctype(bytes)))
}

fn has_unknown_doctype(bytes: &[u8]) -> bool {
    DOCTYPE
        .captures_iter(bytes)
        .any(|found| found.get(1).is_none())
}

fn attribute(element: &BytesStart<'_>, name: &str) -> Option<String> {
    let found = element.try_get_attribute(name).ok()??;
    let value = found.normalized_value(XmlVersion::Implicit1_0).ok()?;
    Some(value.into_owned())
}

fn elements(text: &str, mut visit: impl FnMut(&BytesStart<'_>) -> Option<()>) -> Option<()> {
    let mut reader = Reader::from_str(text);
    loop {
        match reader.read_event().ok()? {
            Event::Start(element) | Event::Empty(element) => visit(&element)?,
            Event::Eof => return Some(()),
            _ => {}
        }
    }
}

fn is_url(value: &str) -> bool {
    value.find(':').is_some_and(|at| at > 1)
}

pub(super) fn package_files(files: &[PathBuf]) -> impl Iterator<Item = PathBuf> {
    let folders: BTreeSet<&Path> = files.iter().filter_map(|file| file.parent()).collect();
    folders
        .into_iter()
        .flat_map(|folder| ["package-info.java", "package.html"].map(|name| folder.join(name)))
}

struct Reads {
    files: Vec<PathBuf>,
    packages: bool,
}

fn checkstyle_reads(root: &Path, rules: &Prepared) -> Option<Reads> {
    let source = &rules.source;
    let packages = source == Path::new("/sun_checks.xml");
    if (packages || source == Path::new("/google_checks.xml")) && !rasp_write::is_file(source) {
        return Some(Reads {
            files: CHECKSTYLE_DEFAULTS.map(|name| root.join(name)).into(),
            packages,
        });
    }
    let text = rasp_write::read_to_string(source).ok()?;
    let folder = dunce::simplified(source.parent()?);
    let mut reads = Reads {
        files: vec![source.clone()],
        packages: false,
    };
    elements(&text, |element| {
        let name = attribute(element, "name");
        match element.local_name().as_ref() {
            "module" => {
                reads.packages |= name?.contains("JavadocPackage");
            }
            "property" => {
                let name = name?;
                if name == "cacheFile" {
                    return None;
                }
                let expanded = |value: &str| expand(value, folder, &rules.properties);
                let mut value = attribute(element, "value")?;
                if value.contains("$$") {
                    return None;
                }
                if is_unset(&expanded(&value)) {
                    value = attribute(element, "default")?;
                }
                let parts: Vec<&str> = if name == "headerFiles" {
                    value.split(',').map(str::trim).collect()
                } else {
                    vec![&value]
                };
                let known = CHECKSTYLE_FILES.contains(&name.as_str());
                for part in parts {
                    let path = expanded(part);
                    if path.contains("${") || (known && is_url(&path)) {
                        return None;
                    }
                    let paths = super::checkstyle_config::places(root, folder, &path);
                    if known {
                        reads.files.extend(paths);
                    } else if paths.iter().any(|path| rasp_write::is_file(path)) {
                        return None;
                    }
                }
            }
            _ => {}
        }
        Some(())
    })?;
    Some(reads)
}

fn expand(value: &str, folder: &Path, properties: &[String]) -> String {
    let expanded = properties
        .iter()
        .filter_map(|property| property.strip_prefix("-D")?.split_once('='))
        .fold(value.to_owned(), |value, (name, with)| {
            value.replace(&format!("${{{name}}}"), with)
        });
    expanded.replace("${config_loc}", &folder.to_string_lossy())
}

fn is_unset(value: &str) -> bool {
    let mut names = value.split("${").skip(1).peekable();
    names.peek().is_some()
        && names.all(|name| {
            ["checkstyle.", "org.checkstyle."]
                .iter()
                .any(|prefix| name.starts_with(prefix))
        })
}

pub(crate) fn library(binary: &Path) -> Option<PathBuf> {
    let folder = binary.parent()?;
    let mut places = [Some(folder), folder.parent()].into_iter().flatten();
    let found = places.find(|place| place.join("lib").is_dir());
    Some(found.unwrap_or(folder).join("lib"))
}

fn pmd_libraries(tool: &Tool) -> Option<String> {
    let folder = library(&tool.binary().ok()?)?;
    let mut jars: Vec<PathBuf> = rasp_write::list(&folder)
        .ok()?
        .iter()
        .map(std::fs::DirEntry::path)
        .collect();
    if jars
        .iter()
        .any(|jar| PMD_FOLDERS.iter().any(|name| jar.ends_with(name)))
    {
        return None;
    }
    jars.sort_unstable();
    let stamps: Option<Vec<String>> = jars.iter().map(|jar| stamp(jar)).collect();
    Some(stamps?.join("\n"))
}

fn pmd_reads(root: &Path, source: &Path) -> Option<Vec<PathBuf>> {
    if PMD_FOLDERS.iter().any(|name| root.join(name).exists()) {
        return None;
    }
    if source == Path::new(QUICKSTART) {
        return Some(Vec::new());
    }
    let text = rasp_write::read_to_string(source).ok()?;
    elements(&text, |element| {
        if attribute(element, "value").is_some_and(|value| rasp_write::is_file(&root.join(value))) {
            return None;
        }
        let Some(reference) = attribute(element, "ref") else {
            return Some(());
        };
        let known = PMD_FOLDERS.iter().any(|folder| {
            reference
                .strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('/'))
        });
        (known && !reference.contains([',', ':'])).then_some(())
    })?;
    Some(vec![source.to_path_buf()])
}

#[cfg(test)]
mod tests {
    use super::{checkstyle_reads, expand, is_unset, is_url, library, reads_more};
    use crate::tools::checkstyle_config::Prepared;
    use std::path::Path;

    #[test]
    fn the_libraries_of_pmd_are_beside_its_program_or_above_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("lib")).unwrap();
        std::fs::create_dir_all(root.join("bin")).unwrap();
        for program in ["LICENSE", "bin/pmd"] {
            assert_eq!(library(&root.join(program)), Some(root.join("lib")));
        }
        let lost = root.join("bin/bin/pmd");
        assert_eq!(library(&lost), Some(root.join("bin/bin/lib")));
    }

    #[test]
    fn a_property_is_unset_only_when_no_jvm_can_set_it() {
        let folder = Path::new("folder");
        let header = ["-Dcheckstyle.header.file=h.txt".to_owned()];
        assert_eq!(expand("${config_loc}/a.xml", folder, &[]), "folder/a.xml");
        let set = ["-Dconfig_loc=other".to_owned()];
        assert_eq!(expand("${config_loc}/a.xml", folder, &set), "other/a.xml");
        assert_eq!(
            expand("${checkstyle.header.file}", folder, &header),
            "h.txt"
        );
        assert!(is_unset(
            "${org.checkstyle.google.suppressionfilter.config}"
        ));
        assert!(!is_unset("${checkstyle.a}/${user.dir}"));
        assert!(!is_unset("a.xml"));
    }

    #[test]
    fn only_a_document_type_checkstyle_ships_is_followed() {
        let known = r#"PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN""#;
        let site = "https://checkstyle.org/dtds/configuration_1_3.dtd";
        for (declared, is_followed) in [
            (format!("<!DOCTYPE module {known}\n  \"{site}\">"), true),
            (
                "<!DOCTYPE suppressions PUBLIC \"-//Puppy Crawl//DTD Suppressions 1.1//EN\" \"http://www.puppycrawl.com/dtds/suppressions_1_1.dtd\">"
                    .to_owned(),
                true,
            ),
            (String::new(), true),
            (format!("<!DOCTYPE module {known} \"checks.dtd\">"), false),
            (
                format!("<!DOCTYPE module PUBLIC \"-//acme//checks//EN\" \"{site}\">"),
                false,
            ),
            (
                format!("<!DOCTYPE module PUBLIC '-//acme//checks//EN' \"{site}\">"),
                false,
            ),
            ("<!DOCTYPE module SYSTEM \"checks.dtd\">".to_owned(), false),
            (
                format!("<!DOCTYPE suppressions {known} \"{site}\">"),
                false,
            ),
            (format!("<!DOCTYPE module {known} \"{site}\" []>"), false),
        ] {
            let text = format!("<?xml version=\"1.0\"?>\n{declared}\n<module name=\"Checker\"/>");
            assert_eq!(
                !reads_more(Path::new("checks.xml"), text.as_bytes()),
                is_followed,
                "{declared}"
            );
        }
    }

    #[test]
    fn text_in_another_encoding_is_not_followed() {
        let path = Path::new("quiet.xml");
        assert!(!reads_more(path, "<a b=\"\u{e9}\"/>".as_bytes()));
        assert!(!reads_more(Path::new("A.java"), b"class \xe9 {}"));
        for bytes in [&b"\x4c\x6f\xa7\x94\x93"[..], b"<a b=\"\xe9\"/>"] {
            assert!(reads_more(path, bytes), "{bytes:?}");
        }
    }

    #[test]
    fn a_drive_is_not_a_url() {
        for url in ["file:/a.xml", "jar:file:/a.jar!/a.xml", "https://a.b/c"] {
            assert!(is_url(url), "{url}");
        }
        for path in ["C:\\a.xml", "C:/a.xml", "a/b.xml", "/a.xml"] {
            assert!(!is_url(path), "{path}");
        }
    }

    #[test]
    fn a_file_the_config_names_is_found_by_its_real_path() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("co,mma");
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(root.join("config/quiet.xml"), "quiet").unwrap();
        let source = root.join("config/checkstyle.xml");
        for (name, value, follows) in [
            ("file", "${config_loc}/quiet.xml", true),
            ("file", "config/quiet.xml", true),
            ("headerFile", "quiet.xml", true),
            ("headerFiles", "x.txt, ${config_loc}/quiet.xml", true),
            ("other", "nothing.xml", true),
            ("other", "quiet.xml", false),
            ("cacheFile", "nothing", false),
        ] {
            let config =
                format!(r#"<module name="A"><property name="{name}" value="{value}"/></module>"#);
            std::fs::write(&source, config).unwrap();
            let rules = Prepared::plain(source.to_str().unwrap().to_owned());
            let reads = checkstyle_reads(&root, &rules);
            assert_eq!(reads.is_some(), follows, "{name} {value}");
            if follows && name != "other" {
                assert!(
                    reads
                        .unwrap()
                        .files
                        .iter()
                        .any(|path| std::fs::read(path).is_ok_and(|bytes| bytes == b"quiet")),
                    "{name} {value}"
                );
            }
        }
    }
}
