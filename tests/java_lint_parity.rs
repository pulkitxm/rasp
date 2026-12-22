use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

type Key = (String, u64, u64, String);

fn parity(var: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(var) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{var} must point at the official tool in CI"
    );
    None
}

struct Official {
    java: PathBuf,
    tool: PathBuf,
}

fn official(tool: &str) -> Option<Official> {
    Some(Official {
        java: parity("RASP_PARITY_JAVA")?,
        tool: parity(tool)?,
    })
}

const FILES: &[(&str, &str)] = &[
    (
        "src/main/java/demo/App.java",
        "package demo;\nimport java.util.List;\npublic class App {\n  public static void main(String[] args){ int x=1; if(x==1){} System.out.println(\"hi\"); }\n}\n",
    ),
    (
        "src/main/java/demo/Box.java",
        "package demo;\n\nclass Box {\n    private int Value;\n    void set(int v) { try { Value = v; } catch (Exception e) {} }\n}\n",
    ),
];

fn cases(folder: &str) -> Vec<(String, Vec<u8>)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("crates/rasp-java/tests")
        .join(folder);
    let mut found: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "java")
        })
        .map(|path| {
            let name = path.file_name().unwrap().to_str().unwrap();
            (format!("cases/{name}"), std::fs::read(&path).unwrap())
        })
        .collect();
    found.extend(
        FILES
            .iter()
            .map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec())),
    );
    found
}

fn project(files: &[(String, Vec<u8>)], config: Option<&str>) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    if let Some(config) = config {
        std::fs::write(root.join("rasp.toml"), config).unwrap();
    }
    (dir, root)
}

fn rasp_findings(root: &Path, java: &Path, prefix: &str) -> BTreeSet<Key> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_JAVA", java)
        .env_remove("RASP_CHECKSTYLE")
        .env_remove("RASP_PMD")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    assert!(
        output.status.code().is_some_and(|code| code < 2),
        "rasp lint failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "rasp lint printed invalid JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["rule"].as_str().unwrap().starts_with(prefix))
        .map(|d| {
            (
                d["path"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn relative(root: &Path, path: &str) -> String {
    let path = root.join(path);
    dunce::simplified(&path)
        .strip_prefix(dunce::simplified(root))
        .unwrap_or(&path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn checkstyle(official: &Official, root: &Path, config: &str, names: &[String]) -> BTreeSet<Key> {
    let output = Command::new(&official.java)
        .arg("-jar")
        .arg(&official.tool)
        .args(["-c", config])
        .args(names)
        .current_dir(root)
        .output()
        .unwrap();
    let pattern =
        regex::Regex::new(r"^\[(?:WARN|ERROR|INFO)\] (.+?):(\d+):(?:(\d+):)? .* \[(\w+)\]$")
            .unwrap();
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| pattern.captures(line))
        .map(|caps| {
            (
                relative(root, &caps[1]),
                caps[2].parse().unwrap(),
                caps.get(3).map_or(1, |m| m.as_str().parse().unwrap()),
                format!("checkstyle/{}", &caps[4]),
            )
        })
        .collect()
}

fn pmd(official: &Official, root: &Path, rules: &str, names: &[String]) -> BTreeSet<Key> {
    let output = Command::new(&official.tool)
        .args(["check", "--no-cache", "--no-progress", "-f", "json", "-R"])
        .args([rules, "-d", &names.join(",")])
        .current_dir(root)
        .env("JAVA_HOME", official.java.ancestors().nth(2).unwrap())
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "pmd printed invalid JSON ({e}): {}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    let mut found = BTreeSet::new();
    for file in report["files"].as_array().unwrap() {
        for violation in file["violations"].as_array().unwrap() {
            _ = found.insert((
                relative(root, file["filename"].as_str().unwrap()),
                violation["beginline"].as_u64().unwrap(),
                violation["begincolumn"].as_u64().unwrap(),
                format!("pmd/{}", violation["rule"].as_str().unwrap()),
            ));
        }
    }
    found
}

fn names(files: &[(String, Vec<u8>)]) -> Vec<String> {
    files.iter().map(|(name, _)| name.clone()).collect()
}

fn assert_same(found: &BTreeSet<Key>, want: &BTreeSet<Key>) {
    let missing: Vec<&Key> = want.difference(found).take(20).collect();
    let extra: Vec<&Key> = found.difference(want).take(20).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing {missing:#?}\nextra {extra:#?}"
    );
}

#[test]
fn built_in_rules_match_checkstyle() {
    let Some(official) = official("RASP_PARITY_CHECKSTYLE") else {
        return;
    };
    let files = cases("checkstyle");
    let (_dir, root) = project(&files, None);
    let want = checkstyle(&official, &root, "/google_checks.xml", &names(&files));
    assert!(want.len() >= 1000, "{}", want.len());
    let found = rasp_findings(&root, Path::new("no-java-here"), "checkstyle/");
    assert_same(&found, &want);
}

#[test]
fn built_in_rules_match_pmd() {
    let Some(official) = official("RASP_PARITY_PMD") else {
        return;
    };
    let files = cases("pmd");
    let (_dir, root) = project(&files, Some("[lint.java]\nengine = \"pmd\"\n"));
    let want = pmd(
        &official,
        &root,
        "rulesets/java/quickstart.xml",
        &names(&files),
    );
    assert!(want.len() >= 300, "{}", want.len());
    let found = rasp_findings(&root, Path::new("no-java-here"), "pmd/");
    assert_same(&found, &want);
}

const OWN_CHECKSTYLE: &str = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN"
  "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker">
  <property name="severity" value="warning"/>
  <module name="SuppressionFilter">
    <property name="file" value="config/suppressions.xml"/>
  </module>
  <module name="LineLength">
    <property name="max" value="90"/>
  </module>
  <module name="JavadocPackage"/>
  <module name="TreeWalker">
    <module name="NeedBraces">
      <property name="severity" value="error"/>
    </module>
    <module name="MagicNumber"/>
    <module name="MethodLength">
      <property name="max" value="20"/>
      <property name="countEmpty" value="false"/>
    </module>
    <module name="FinalParameters">
      <property name="id" value="Parameters"/>
    </module>
  </module>
</module>
"#;

const SUPPRESSIONS: &str = r#"<?xml version="1.0"?>
<!DOCTYPE suppressions PUBLIC "-//Checkstyle//DTD SuppressionFilter Configuration 1.2//EN"
  "https://checkstyle.org/dtds/suppressions_1_2.dtd">
<suppressions>
  <suppress checks="MagicNumber" files="Box\.java"/>
  <suppress id="Parameters" files="cases" lines="1-60"/>
</suppressions>
"#;

#[test]
fn built_in_rules_match_checkstyle_with_a_file_of_the_project() {
    let Some(official) = official("RASP_PARITY_CHECKSTYLE") else {
        return;
    };
    let mut files = cases("checkstyle");
    let mut sources = names(&files);
    sources.sort();
    for (name, text) in [
        ("checkstyle.xml", OWN_CHECKSTYLE),
        ("config/suppressions.xml", SUPPRESSIONS),
    ] {
        files.push((name.to_owned(), text.as_bytes().to_vec()));
    }
    let (_dir, root) = project(&files, None);
    let want = checkstyle(&official, &root, "checkstyle.xml", &sources);
    assert!(want.len() >= 100, "{}", want.len());
    let found = rasp_findings(&root, Path::new("no-java-here"), "checkstyle/");
    assert_same(&found, &want);
}

#[test]
fn a_checkstyle_file_of_the_project_runs_checkstyle_in_chunks() {
    let Some(official) = official("RASP_PARITY_CHECKSTYLE") else {
        return;
    };
    let mut files = cases("checkstyle");
    files.extend((0..600).map(|n| {
        let text = format!("package demo.many;\n\nclass Item{n} {{\n\tint value;\n}}\n");
        (format!("many/Item{n}.java"), text.into_bytes())
    }));
    let sources = names(&files);
    files.push((
        "checkstyle.xml".to_owned(),
        concat!(
            "<?xml version=\"1.0\"?>\n",
            "<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\"\n",
            "  \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n",
            "<module name=\"Checker\">\n",
            "  <module name=\"FileTabCharacter\"/>\n",
            "  <module name=\"TreeWalker\"><module name=\"JavadocMethod\">\n",
            "    <property name=\"validateThrows\" value=\"true\"/>\n",
            "  </module></module>\n",
            "</module>\n",
        )
        .as_bytes()
        .to_vec(),
    ));
    let (_dir, root) = project(&files, None);
    let want = checkstyle(&official, &root, "checkstyle.xml", &sources);
    assert!(want.len() >= 600, "{}", want.len());
    assert_same(&rasp_findings(&root, &official.java, "checkstyle/"), &want);
}

const PMD_RULES: &str = r#"<?xml version="1.0"?>
<ruleset name="own" xmlns="http://pmd.sourceforge.net/ruleset/2.0.0">
  <description>Own rules</description>
  <rule ref="rulesets/java/quickstart.xml">
    <exclude name="ControlStatementBraces"/>
  </rule>
  <rule ref="category/java/errorprone.xml/AssignmentInOperand">
    <priority>1</priority>
    <properties>
      <property name="allowIncrementDecrement" value="true"/>
    </properties>
  </rule>
  <rule ref="category/java/codestyle.xml/ShortVariable"/>
  <rule ref="category/java/bestpractices.xml/SystemPrintln"/>
  <exclude-pattern>.*/Naming.*</exclude-pattern>
</ruleset>
"#;

const OWN_PMD_RULE: &str = r#"<?xml version="1.0"?>
<ruleset name="own" xmlns="http://pmd.sourceforge.net/ruleset/2.0.0">
  <description>Own rules</description>
  <rule name="OwnRule" language="java" message="A method"
    class="net.sourceforge.pmd.lang.rule.xpath.XPathRule">
    <priority>3</priority>
    <properties>
      <property name="xpath"><value>//MethodDeclaration</value></property>
    </properties>
  </rule>
</ruleset>
"#;

fn pmd_file(rules: &str) -> (String, Vec<u8>) {
    ("pmd.xml".to_owned(), rules.as_bytes().to_vec())
}

#[test]
fn built_in_rules_match_pmd_with_a_ruleset_of_the_project() {
    let Some(official) = official("RASP_PARITY_PMD") else {
        return;
    };
    let mut files = cases("pmd");
    let sources = names(&files);
    files.push(pmd_file(PMD_RULES));
    let (_dir, root) = project(&files, Some("[lint.java]\nengine = \"pmd\"\n"));
    let want = pmd(&official, &root, "pmd.xml", &sources);
    assert!(want.len() >= 300, "{}", want.len());
    let found = rasp_findings(&root, Path::new("no-java-here"), "pmd/");
    assert_same(&found, &want);
}

#[test]
fn a_pmd_file_of_the_project_runs_pmd() {
    let Some(official) = official("RASP_PARITY_PMD") else {
        return;
    };
    let mut files = cases("pmd");
    let sources = names(&files);
    files.push(pmd_file(OWN_PMD_RULE));
    let (_dir, root) = project(&files, Some("[lint.java]\nengine = \"pmd\"\n"));
    let want = pmd(&official, &root, "pmd.xml", &sources);
    assert!(want.len() >= 10, "{}", want.len());
    assert_same(&rasp_findings(&root, &official.java, "pmd/"), &want);
}

#[test]
fn pmd_reads_a_path_with_a_comma() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let named = "src/main/java/demo/a,b/Box.java";
    let files = [
        (FILES[1].0.to_owned(), FILES[1].1.as_bytes().to_vec()),
        (named.to_owned(), FILES[1].1.as_bytes().to_vec()),
        pmd_file(OWN_PMD_RULE),
    ];
    let (_dir, root) = project(&files, Some("[lint.java]\nengine = \"pmd\"\n"));
    let found = rasp_findings(&root, &java, "pmd/");
    let at = |path: &str| -> BTreeSet<(u64, u64, String)> {
        found
            .iter()
            .filter(|key| key.0 == path)
            .map(|key| (key.1, key.2, key.3.clone()))
            .collect()
    };
    let want = at("src/main/java/demo/Box.java");
    assert!(!want.is_empty(), "PMD reports the plain path");
    assert_eq!(at(named), want);
}
