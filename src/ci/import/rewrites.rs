use std::sync::LazyLock;

use regex::Regex;

fn all(forms: &[&str]) -> Vec<Regex> {
    forms
        .iter()
        .filter_map(|form| Regex::new(form).ok())
        .collect()
}

static WRITES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    all(&[
        r#"\bopen\s*\(?\s*[^,;\n]+,\s*["']\+?>{1,2}[^"',]*["']\s*,\s*([^,;)\n]+)"#,
        r#"\bopen\s*\(?\s*[^,;\n]+,\s*["']\+?>{1,2}\s*([^"',\s]+)["']"#,
        r#"\bopen\(\s*([^,\n]+?)\s*,\s*(?:mode\s*=\s*)?["'](?:w|a|r\+|rb\+|x)"#,
        r"([\w.\x22']+|Path\([^()\n]*\))\.write_(?:text|bytes)\(",
        r"(?:File|IO)\.write\(?\s*([^,\n]+?)\s*,",
        r"\b(?:writeFile|writeFileSync|createWriteStream|outputFile|outputFileSync|file_put_contents|writeTextFile|writeTextFileSync)\(\s*([^,\n]+?)\s*[,)]",
    ])
});

static READS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    all(&[
        r#"\bopen\s*\(?\s*[^,;\n]+,\s*["']<[^"',]*["']\s*,\s*([^,;)\n]+)"#,
        r#"\bopen\s*\(?\s*[^,;\n]+,\s*["']<\s*([^"',\s]+)["']"#,
        r#"\bopen\(\s*([^,()\n]+?)\s*(?:\)|,\s*(?:mode\s*=\s*)?["']r[bt]?["']|,\s*encoding)"#,
        r"([\w.\x22']+|Path\([^()\n]*\))\.read_(?:text|bytes)\(",
        r"(?:File|IO)\.(?:read|readlines|foreach)\(?\s*([^,()\n]+)",
        r"\b(?:readFile|readFileSync|readJson|readJsonSync|file_get_contents|readTextFile|readTextFileSync)\(\s*([^,()\n]+?)\s*[,)]",
    ])
});

static IN_PLACE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\$\^I\b|\bfileinput\.(?:input|FileInput)\([^)]*inplace|\A#![^\n]*\s-\w*i").ok()
});

static QUOTED: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"["']([^"'\n]+)["']"#).ok());

const MOST_VARIABLES: usize = 100;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Written {
    pub(super) files: Vec<String>,
    pub(super) edits_unnamed: bool,
}

fn targets(forms: &[Regex], text: &str) -> Vec<String> {
    let mut found: Vec<String> = forms
        .iter()
        .flat_map(|form| form.captures_iter(text))
        .filter_map(|found| Some(found.get(1)?.as_str().trim().to_owned()))
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

fn name_in(text: &str) -> Option<String> {
    let mut quoted = QUOTED.as_ref()?.captures_iter(text);
    let mut name = quoted.next()?.get(1)?.as_str();
    if quoted.next().is_some() {
        return None;
    }
    while let Some(rest) = name.strip_prefix("./").or_else(|| name.strip_prefix("../")) {
        name = rest;
    }
    Some(name.to_owned())
}

fn value_of(name: &str, text: &str) -> Option<String> {
    let bare = name.trim_start_matches('$');
    let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if bare.is_empty() || !bare.chars().all(is_plain) {
        return None;
    }
    let set = Regex::new(&format!(
        r"(?m)(?:^|[\s$]){bare}\s*(?::[^=\n]+)?=([^=\n][^\n]*)"
    ))
    .ok()?;
    let mut values = set
        .captures_iter(text)
        .map(|found| found.get(1).and_then(|value| name_in(value.as_str())));
    let first = values.next()??;
    values.next().is_none().then_some(first)
}

pub(super) fn written_by(text: &str) -> Written {
    let written = targets(&WRITES, text);
    let mut found = Written::default();
    if IN_PLACE.as_ref().is_none_or(|form| form.is_match(text)) {
        found.edits_unnamed = true;
    }
    if written.is_empty() {
        return found;
    }
    let read = targets(&READS, text);
    let mut looked_up = 0;
    for target in written {
        let named = if target.contains(['"', '\'']) {
            name_in(&target)
        } else if looked_up == MOST_VARIABLES {
            None
        } else {
            looked_up += 1;
            value_of(&target, text)
        };
        match named {
            Some(file) if !file.is_empty() => found.files.push(file),
            _ => found.edits_unnamed |= read.contains(&target),
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Written, written_by};

    fn files(names: &[&str]) -> Written {
        Written {
            files: names.iter().map(|&name| name.to_owned()).collect(),
            edits_unnamed: false,
        }
    }

    #[test]
    fn a_script_that_writes_what_it_read_edits_its_files() {
        for text in [
            "my $f = $ARGV[0] || '';\nopen(F, \"<\", $f) or die;\nopen(O, \">\", $f) or die;\n",
            "open(my $in, \"<$f\"); open(my $out, \">$f\");",
            "for path in sys.argv[1:]:\n    text = open(path).read()\n    open(path, 'w').write(text)\n",
            "text = path.read_text()\npath.write_text(text)\n",
            "const text = fs.readFileSync(file, 'utf8');\nfs.writeFileSync(file, text + 1);",
            "File.write(name, File.read(name).strip)",
            "for line in fileinput.input(files, inplace=True):\n  pass\n",
            "#!/usr/bin/perl -pi\ns/a/b/;\n",
            "file_put_contents($f, strtr(file_get_contents($f), $map));",
        ] {
            assert!(written_by(text).edits_unnamed, "{text}");
        }
        for text in [
            "print(open(path).read())\n",
            "text = open(source).read()\nopen(target, 'w').write(text)\n",
            "fs.readFileSync(file); fs.writeFileSync(out, 'x');",
            "#!/usr/bin/env python3 -u\nprint(1)\n",
        ] {
            assert_eq!(written_by(text), Written::default(), "{text}");
        }
    }

    #[test]
    fn a_file_a_script_names_is_found() {
        for (text, wanted) in [
            (
                "const file = new URL(\"../package.json\", import.meta.url);\nfs.writeFileSync(file, content);",
                "package.json",
            ),
            ("fs.writeFileSync('dist/a.js', code)", "dist/a.js"),
            ("open(\"notes.txt\", \"w\")", "notes.txt"),
            ("Path('docs/a.md').write_text(text)", "docs/a.md"),
            (
                "OUT = 'docs/b.md'\nwith open(OUT, 'w') as f:\n",
                "docs/b.md",
            ),
        ] {
            assert_eq!(written_by(text), files(&[wanted]), "{text}");
        }
    }
}
