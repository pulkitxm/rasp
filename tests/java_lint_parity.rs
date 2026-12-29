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

fn demo(config: Option<&str>) -> (tempfile::TempDir, PathBuf) {
    let files = FILES
        .iter()
        .map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec()))
        .collect::<Vec<_>>();
    project(&files, config)
}

fn rasp(root: &Path, java: &Path, args: &[&str]) -> std::process::Output {
    rasp_with(root, java, args, &[])
}

fn rasp_with(
    root: &Path,
    java: &Path,
    args: &[&str],
    envs: &[(&str, &str)],
) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_JAVA", java)
        .env_remove("RASP_CHECKSTYLE")
        .env_remove("RASP_PMD")
        .env_remove("GITHUB_ACTIONS")
        .envs(envs.iter().copied())
        .output()
        .unwrap()
}

fn rasp_findings(root: &Path, java: &Path, prefix: &str) -> BTreeSet<Key> {
    findings(
        &rasp(root, java, &["lint", "--output-format", "json", "."]),
        prefix,
    )
}

fn findings(output: &std::process::Output, prefix: &str) -> BTreeSet<Key> {
    assert!(
        output.status.code().is_some_and(|code| code < 2),
        "rasp lint failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    reported(output, prefix)
}

fn incomplete(output: &std::process::Output, prefix: &str) -> BTreeSet<Key> {
    assert_eq!(
        output.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    reported(output, prefix)
}

fn reported(output: &std::process::Output, prefix: &str) -> BTreeSet<Key> {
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
    printed(root, &output)
}

fn printed(root: &Path, output: &std::process::Output) -> BTreeSet<Key> {
    let pattern =
        regex::Regex::new(r"^\[(?:WARN|ERROR|INFO)\] (.+?):(\d+):(?:(\d+):)? .* \[([^\]]+)\]$")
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
    for error in report["processingErrors"].as_array().unwrap() {
        let path = relative(root, error["filename"].as_str().unwrap());
        _ = found.insert((path, 1, 1, "pmd/processing-error".to_owned()));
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

#[test]
fn built_in_rules_match_the_pmd_categories_a_build_names() {
    let Some(official) = official("RASP_PARITY_PMD") else {
        return;
    };
    let rules = [
        "bestpractices",
        "codestyle",
        "design",
        "documentation",
        "errorprone",
        "multithreading",
        "performance",
        "security",
    ]
    .map(|name| format!("category/java/{name}.xml"));
    let mut files = cases("pmd");
    files.retain(|(name, _)| name != "cases/LoggerFields.java");
    files.push((
        "build.gradle".to_owned(),
        format!("pmd {{ ruleSets = ['{}'] }}\n", rules.join("', '")).into_bytes(),
    ));
    let (_dir, root) = project(&files, Some("[lint.java]\nengine = \"pmd\"\n"));
    drop(files.pop());
    let mut want = pmd(&official, &root, &rules.join(","), &names(&files));
    let crash_of_pmd = ("cases/AssertNew.java", 1, 1, "pmd/processing-error");
    want.retain(|(path, line, column, rule)| {
        (path.as_str(), *line, *column, rule.as_str()) != crash_of_pmd
    });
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

const OFFICIAL_CHECKSTYLE: &str = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN"
  "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker">
  <module name="FileTabCharacter"/>
  <module name="TreeWalker">
    <module name="JavadocMethod">
      <property name="violateExecutionOnNonTightHtml" value="true"/>
    </module>
    <module name="WhitespaceAround"/>
  </module>
</module>
"#;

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
        OFFICIAL_CHECKSTYLE.as_bytes().to_vec(),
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

const NAMED_RULES: &str = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN" "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker">
  <module name="TreeWalker">
    <module name="MemberName"/>
    <module name="EmptyBlock"/>
  </module>
</module>
"#;

const NAMED_SUPPRESSIONS: &str = r#"<?xml version="1.0"?>
<!DOCTYPE suppressions PUBLIC "-//Checkstyle//DTD SuppressionFilter Configuration 1.2//EN" "https://checkstyle.org/dtds/suppressions_1_2.dtd">
<suppressions>
  <suppress checks="MemberName" files="Box\.java"/>
</suppressions>
"#;

fn write(root: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn checkstyle_rules(root: &Path, java: &Path) -> BTreeSet<(String, String)> {
    rasp_findings(root, java, "checkstyle/")
        .into_iter()
        .map(|(path, _, _, rule)| (path, rule))
        .collect()
}

fn member_name() -> (String, String) {
    (
        "src/main/java/demo/Box.java".to_owned(),
        "checkstyle/MemberName".to_owned(),
    )
}

fn empty_blocks() -> BTreeSet<(String, String)> {
    BTreeSet::from([(
        "src/main/java/demo/App.java".to_owned(),
        "checkstyle/EmptyBlock".to_owned(),
    )])
}

fn all_named() -> BTreeSet<(String, String)> {
    let mut rules = empty_blocks();
    _ = rules.insert(member_name());
    rules
}

fn pom(plugin: &str) -> String {
    format!(
        "<project>\n  <properties>\n    <style.dir>etc/style</style.dir>\n  </properties>\n  <build><plugins>\n    <plugin><artifactId>maven-surefire-plugin</artifactId><configuration><configLocation>none.xml</configLocation></configuration></plugin>\n    <plugin>\n      <groupId>org.apache.maven.plugins</groupId>\n      <artifactId>maven-checkstyle-plugin</artifactId>\n{plugin}\n    </plugin>\n  </plugins></build>\n</project>\n"
    )
}

#[test]
fn lint_uses_the_checkstyle_config_named_in_the_pom() {
    let java = Path::new("no-java-here");
    let plain =
        "<configuration><configLocation>${style.dir}/rules.xml</configLocation></configuration>";
    let suppressed = "<executions><execution><configuration><configLocation>${project.basedir}/etc/style/rules.xml</configLocation><suppressionsLocation>etc/style/quiet.xml</suppressionsLocation></configuration></execution></executions>";
    for (plugin, want) in [(plain, all_named()), (suppressed, empty_blocks())] {
        let (_dir, root) = demo(None);
        write(
            &root,
            &[
                ("pom.xml", &pom(plugin)),
                ("etc/style/rules.xml", NAMED_RULES),
                ("etc/style/quiet.xml", NAMED_SUPPRESSIONS),
            ],
        );
        assert_eq!(checkstyle_rules(&root, java), want, "{plugin}");
    }
}

#[test]
fn lint_uses_the_checkstyle_config_named_in_a_gradle_file() {
    let java = Path::new("no-java-here");
    for (script, text) in [
        (
            "build.gradle",
            "checkstyle {\n    configFile = rootProject.file('etc/style/checkstyle.xml')\n}\n",
        ),
        (
            "build.gradle.kts",
            "checkstyle {\n    configFile = file(\"$rootDir/etc/style/checkstyle.xml\")\n}\n",
        ),
        (
            "buildSrc/src/main/kotlin/demo.java-conventions.gradle.kts",
            "checkstyle {\n    configDirectory.set(rootProject.file(\"etc/style\"))\n}\n",
        ),
    ] {
        let (_dir, root) = demo(None);
        write(
            &root,
            &[(script, text), ("etc/style/checkstyle.xml", NAMED_RULES)],
        );
        assert_eq!(checkstyle_rules(&root, java), all_named(), "{script}");
    }
}

#[test]
fn lint_finds_a_checkstyle_config_by_its_name_in_the_folder_that_the_build_sets() {
    let java = Path::new("no-java-here");
    let around = |script: &str| {
        format!("allprojects {{\n    val folder = File(rootDir, \"etc/style\")\n{script}}}\n")
    };
    for (script, text) in [
        (
            "build.gradle.kts",
            "val rules = File(rootDir, \"etc/style\")\ncheckstyle {\n    configDirectory.set(rules)\n    configFile = configDirectory.get().file(\"checker.xml\").asFile\n}\n".to_owned(),
        ),
        (
            "build.gradle.kts",
            around("    checkstyle {\n        configDirectory.set(folder)\n        configFile = folder.resolve(\"checker.xml\")\n    }\n"),
        ),
        (
            "build.gradle",
            "checkstyle {\n    configDirectory = file('etc/style')\n    configFile = configDirectory.file('checker.xml').get().asFile\n}\n".to_owned(),
        ),
    ] {
        let (_dir, root) = demo(None);
        write(
            &root,
            &[(script, &text), ("etc/style/checker.xml", NAMED_RULES)],
        );
        assert_eq!(checkstyle_rules(&root, java), all_named(), "{text}");
        let output = rasp(&root, java, &["lint"]);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(!errors.contains("heckstyle"), "{text}\n{errors}");
        write(&root, &[("etc/style/checker.xml", "<other/>")]);
        assert_ne!(checkstyle_rules(&root, java), all_named(), "{text}");
    }
}

#[test]
fn lint_finds_a_checkstyle_config_among_the_resources_of_a_module() {
    let java = Path::new("no-java-here");
    let pom = |modules: &str| {
        format!(
            "<project><modules>{modules}</modules><build><plugins><plugin><artifactId>maven-checkstyle-plugin</artifactId><configuration><configLocation>style/rules.xml</configLocation></configuration></plugin></plugins></build></project>"
        )
    };
    let [first, second] =
        ["tools/a", "tools/b"].map(|module| format!("{module}/src/main/resources/style/rules.xml"));
    let modules = "<module>core</module><module> tools/a </module><module>tools/b</module>";
    let (_dir, root) = demo(None);
    write(&root, &[("pom.xml", &pom(modules)), (&first, NAMED_RULES)]);
    assert_eq!(checkstyle_rules(&root, java), all_named());
    let beside = first.replace("style/rules.xml", "hidden.xml");
    let hides = |name: &str| {
        let filter = format!(
            "<module name=\"Checker\"><module name=\"SuppressionFilter\"><property name=\"file\" value=\"{name}\"/></module>"
        );
        NAMED_RULES.replacen("<module name=\"Checker\">", &filter, 1)
    };
    let hidden = |check: &str| {
        format!(
            "<!DOCTYPE suppressions PUBLIC \"-//Checkstyle//DTD SuppressionFilter Configuration 1.2//EN\" \"https://checkstyle.org/dtds/suppressions_1_2.dtd\">\n<suppressions><suppress checks=\"{check}\" files=\".*\"/></suppressions>\n"
        )
    };
    for name in ["/hidden.xml", "hidden.xml"] {
        write(
            &root,
            &[(&first, &hides(name)), (&beside, &hidden("MemberName"))],
        );
        assert_eq!(checkstyle_rules(&root, java), empty_blocks(), "{name}");
        write(&root, &[(&beside, &hidden("NoSuchRule"))]);
        assert_eq!(checkstyle_rules(&root, java), all_named(), "{name}");
    }
    write(&root, &[(&first, NAMED_RULES), (&second, NAMED_RULES)]);
    assert_ne!(checkstyle_rules(&root, java), all_named());
    write(&root, &[("pom.xml", &pom("<module>tools/b</module>"))]);
    assert_eq!(checkstyle_rules(&root, java), all_named());
}

#[test]
fn a_checkstyle_config_in_rasp_toml_wins_over_the_build_file() {
    let java = Path::new("no-java-here");
    let (_dir, root) = demo(Some("[lint.java]\nconfig = \"own.xml\"\n"));
    let own = NAMED_RULES.replace("    <module name=\"MemberName\"/>\n", "");
    write(
        &root,
        &[
            (
                "pom.xml",
                &pom(
                    "<configuration><configLocation>etc/style/rules.xml</configLocation></configuration>",
                ),
            ),
            ("etc/style/rules.xml", NAMED_RULES),
            ("own.xml", &own),
        ],
    );
    assert_eq!(checkstyle_rules(&root, java), empty_blocks());
}

const OLD_RULES: &str = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Puppy Crawl//DTD Check Configuration 1.2//EN" "http://www.puppycrawl.com/dtds/configuration_1_2.dtd">
<module name="Checker">
  <property name="cacheFile" value="${style.cache.file}"/>
  <module name="SuppressionFilter">
    <property name="file" value="${style.suppressions}" default="suppressions.xml"/>
  </module>
  <module name="Header">
    <property name="headerFile" value="${style.header.dir}/java.header"/>
  </module>
  <module name="RegexpHeader">
    <property name="headerFile" value="${config_loc}/java.header.regex"/>
  </module>
  <module name="TreeWalker">
    <module name="FileContentsHolder"/>
    <module name="com.example.style.OwnCheck"/>
    <module name="LineLength">
      <property name="max" value="60"/>
      <property name="tabWidth" value="4"/>
    </module>
    <module name="JavadocMethod">
      <property name="allowMissingPropertyJavadoc" value="true"/>
      <property name="tokens" value="CLASS_DEF, METHOD_DEF"/>
    </module>
    <module name="MemberName"/>
    <module name="EmptyBlock"/>
  </module>
</module>
"#;

#[test]
fn suppression_files_of_the_google_style_count() {
    let Some(official) = official("RASP_PARITY_CHECKSTYLE") else {
        return;
    };
    let (_dir, root) = demo(None);
    let files: Vec<String> = FILES.iter().map(|(name, _)| (*name).to_owned()).collect();
    let all = rasp_findings(&root, Path::new("no-java-here"), "checkstyle/");
    let xpath = r#"<?xml version="1.0"?>
<!DOCTYPE suppressions PUBLIC "-//Checkstyle//DTD SuppressionXpathFilter Experimental Configuration 1.2//EN" "https://checkstyle.org/dtds/suppressions_1_2_xpath_experimental.dtd">
<suppressions>
  <suppress-xpath checks="Indentation" files="Box\.java" query="//*"/>
</suppressions>
"#;
    let plain = NAMED_SUPPRESSIONS.replace("MemberName", "Indentation");
    for (name, text) in [
        ("checkstyle-suppressions.xml", plain.as_str()),
        ("checkstyle-xpath-suppressions.xml", xpath),
    ] {
        write(&root, &[(name, text)]);
        let want = checkstyle(&official, &root, "/google_checks.xml", &files);
        assert!(want.len() < all.len(), "{name}");
        assert_same(
            &rasp_findings(&root, Path::new("no-java-here"), "checkstyle/"),
            &want,
        );
        std::fs::remove_file(root.join(name)).unwrap();
    }
}

#[test]
fn an_old_checkstyle_config_keeps_every_rule_that_still_exists() {
    let java = Path::new("no-java-here");
    let (_dir, root) = demo(None);
    write(
        &root,
        &[
            ("config/checkstyle/checkstyle.xml", OLD_RULES),
            ("config/checkstyle/suppressions.xml", NAMED_SUPPRESSIONS),
        ],
    );
    let found: Vec<(String, u64, String)> = rasp_findings(&root, java, "checkstyle/")
        .into_iter()
        .map(|(path, line, _, rule)| (path, line, rule))
        .collect();
    let config = |line| {
        (
            "config/checkstyle/checkstyle.xml".to_owned(),
            line,
            "checkstyle/config".to_owned(),
        )
    };
    let app = |rule: &str| {
        (
            "src/main/java/demo/App.java".to_owned(),
            4,
            format!("checkstyle/{rule}"),
        )
    };
    assert_eq!(
        found,
        [
            config(8),
            config(11),
            config(15),
            config(16),
            config(22),
            config(23),
            app("LineLength"),
            app("EmptyBlock"),
            (
                "src/main/java/demo/Box.java".to_owned(),
                5,
                "checkstyle/LineLength".to_owned(),
            ),
        ]
    );
}

#[test]
fn a_java_file_that_cannot_be_parsed_leaves_the_others_linted() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let (_dir, root) = demo(None);
    write(&root, &[("checkstyle.xml", OFFICIAL_CHECKSTYLE)]);
    let all = rasp_findings(&root, &java, "checkstyle/");
    for (rel, text) in [
        (
            "src/main/java/demo/Ax.java",
            "package demo;\n\nclass Ax {\n",
        ),
        ("src/main/java/demo/Bad.java", "not java\nat all;\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    assert!(all.iter().any(|(path, ..)| path.ends_with("Box.java")));
    let output = rasp(&root, &java, &["lint", "--output-format", "json", "."]);
    assert_eq!(reported(&output, "checkstyle/"), all);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    for want in [
        "checkstyle could not lint src/main/java/demo/Ax.java: 4:0: mismatched input",
        "checkstyle could not lint src/main/java/demo/Bad.java: 2:0: no viable alternative",
    ] {
        assert!(stderr.contains(want), "{want}\n{stderr}");
    }
}

#[test]
fn a_found_java_file_that_cannot_be_parsed_fails_the_run() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("Bad.java"), "not java\nat all;\n").unwrap();
    let output = rasp(dir.path(), &java, &["lint", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("checkstyle could not lint Bad.java"),
        "{stderr}"
    );
    assert_eq!(output.status.code(), Some(2), "{stderr}");
}

#[test]
fn java_files_with_non_ascii_names_are_linted_without_a_utf8_locale() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let source = FILES[1].1;
    let named = "src/main/java/demo/Caf\u{e9}.java";
    for (config, rules, prefix) in [
        ("", ("checkstyle.xml", OFFICIAL_CHECKSTYLE), "checkstyle/"),
        (
            "[lint.java]\nengine = \"pmd\"\n",
            ("pmd.xml", OWN_PMD_RULE),
            "pmd/",
        ),
    ] {
        let (_dir, root) = demo(Some(config));
        write(&root, &[rules]);
        std::fs::write(root.join(named), source).unwrap();
        let output = rasp_with(
            &root,
            &java,
            &["lint", "--output-format", "json", "."],
            &[("LC_ALL", "C"), ("RASP_NO_CACHE", "1")],
        );
        let found = findings(&output, prefix);
        let at = |path: &str| -> BTreeSet<(u64, u64, String)> {
            found
                .iter()
                .filter(|key| key.0 == path)
                .map(|key| (key.1, key.2, key.3.clone()))
                .filter(|key| key.2 != "checkstyle/OuterTypeFilename")
                .collect()
        };
        let want = at("src/main/java/demo/Box.java");
        assert!(!want.is_empty(), "{prefix} reports the ASCII path");
        assert_eq!(at(named), want, "{prefix}");
    }
}

#[test]
fn a_java_file_is_linted_although_the_locale_of_the_machine_is_not_installed() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let named = "src/main/java/demo/Caf\u{e9}.java";
    for (config, prefix) in [
        ("", "checkstyle/"),
        ("[lint.java]\nengine = \"pmd\"\n", "pmd/"),
    ] {
        let (_dir, root) = demo(Some(config));
        std::fs::write(root.join(named), FILES[1].1).unwrap();
        let output = rasp_with(
            &root,
            &java,
            &["lint", "--output-format", "json", "."],
            &[("LC_ALL", "xx_XX.UTF-8"), ("RASP_NO_CACHE", "1")],
        );
        let found = findings(&output, prefix);
        assert!(found.iter().any(|key| key.0 == named), "{found:?}");
    }
}

#[test]
fn a_broken_java_file_is_named_whatever_the_encoding_of_the_console() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let named = "src/main/java/demo/Caf\u{e9}.java";
    let (_dir, root) = demo(None);
    std::fs::write(root.join(named), "class A {\n").unwrap();
    let output = rasp_with(
        &root,
        &java,
        &["lint", "--output-format", "json", "."],
        &[
            ("JAVA_TOOL_OPTIONS", "-Dstderr.encoding=windows-1252"),
            ("RASP_NO_CACHE", "1"),
        ],
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    let text = format!("{stderr}{}", String::from_utf8_lossy(&output.stdout));
    assert!(
        text.contains(&format!("checkstyle could not lint {named}: ")),
        "{text}"
    );
    assert!(!incomplete(&output, "checkstyle/").is_empty(), "{text}");
}

const OFFICIAL_ONLY: &str = r#"<property name="skipFileOnJavaParseException" value="false"/>"#;

fn checker(inside: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n<module name=\"Checker\">{inside}<module name=\"TreeWalker\"><module name=\"EmptyBlock\"/></module></module>\n"
    )
}

#[test]
fn a_file_that_the_config_leaves_out_is_not_called_unchecked() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let app = "src/main/java/demo/App.java";
    let leave_out = |pattern: &str| {
        format!(
            "<module name=\"BeforeExecutionExclusionFileFilter\"><property name=\"fileNamePattern\" value=\"{pattern}\"/></module>"
        )
    };
    let basedir = "<property name=\"basedir\" value=\"${config_loc}/src/main/java\"/>";
    let (_dir, root) = demo(None);
    write(
        &root,
        &[
            ("src/main/java/module-info.java", "module m {}\n"),
            ("src/main/java/skip/Caf\u{e9}.java", FILES[0].1),
        ],
    );
    for (inside, want) in [
        (leave_out(r"module\-info\.java$|skip"), Some(app)),
        (format!("{basedir}{}", leave_out(r"^skip[\\/]")), Some(app)),
        (
            "<property name=\"fileExtensions\" value=\"xml\"/>".to_owned(),
            None,
        ),
    ] {
        write(&root, &[("checkstyle.xml", &checker(&inside))]);
        let output = rasp(&root, &java, &["lint", "--output-format", "json", "."]);
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["failed"], serde_json::json!([]), "{inside} {report}");
        let paths: BTreeSet<String> = findings(&output, "checkstyle/")
            .into_iter()
            .map(|key| key.0)
            .collect();
        assert_eq!(
            paths,
            want.map(str::to_owned).into_iter().collect(),
            "{inside}"
        );
    }
}

#[test]
fn the_broken_file_is_named_and_not_one_whose_name_holds_the_words_of_the_error() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let (_dir, root) = demo(None);
    let source = FILES[1].1;
    write(
        &root,
        &[
            ("A.java", "class A {\n"),
            ("M.java", source),
            ("processing A.java", source),
            ("z.java", source),
        ],
    );
    let output = rasp(&root, &java, &["lint", "--output-format", "json", "."]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{report}");
    let message = failed[0]["message"].as_str().unwrap();
    assert!(message.starts_with("checkstyle could not lint A.java: "));
    let found = incomplete(&output, "checkstyle/");
    for path in ["M.java", "processing A.java", "z.java"] {
        assert!(found.iter().any(|key| key.0 == path), "{path}: {found:?}");
    }
}

#[test]
fn a_checkstyle_basedir_does_not_change_the_paths_of_findings() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let (_dir, root) = demo(None);
    let config = |basedir: &str| {
        checker(&format!(
            "{basedir}<property name=\"haltOnException\" value=\"false\"/>"
        ))
        .replace(
            "<module name=\"TreeWalker\">",
            &format!("<module name=\"TreeWalker\">{OFFICIAL_ONLY}"),
        )
    };
    write(
        &root,
        &[("Top.java", FILES[0].1), ("src/Bad.java", "class B {\n")],
    );
    let [plain, moved] = [
        "",
        "<property name=\"basedir\" value=\"${config_loc}/src\"/>",
    ]
    .map(|basedir| {
        write(&root, &[("checkstyle.xml", &config(basedir))]);
        let output = rasp(&root, &java, &["lint", "--output-format", "json", "."]);
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        (incomplete(&output, "checkstyle/"), report["failed"].clone())
    });
    assert!(plain.0.iter().any(|key| key.0 == "Top.java"), "{plain:?}");
    assert_eq!(plain.1.as_array().unwrap().len(), 1, "{plain:?}");
    assert_eq!(moved, plain);
}

#[test]
fn a_pmd_rule_that_cannot_run_leaves_the_other_rules() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("a, b");
    write(
        &root,
        &[
            (".git/HEAD", ""),
            ("rasp.toml", "[lint.java]\nengine = \"pmd\"\n"),
            (
                "pmd.xml",
                "<?xml version=\"1.0\"?>\n<ruleset name=\"r\" xmlns=\"http://pmd.sourceforge.net/ruleset/2.0.0\"><description>r</description><rule ref=\"category/java/design.xml\"/></ruleset>\n",
            ),
            (
                "B.java",
                "class B {\n  void f(boolean a, boolean b) {\n    if (a) { if (b) { f(b, a); } }\n  }\n}\n",
            ),
        ],
    );
    let output = rasp(&root, &java, &["lint", "--output-format", "json", "."]);
    let found = findings(&output, "pmd/");
    let has = |path: &str, line: u64, rule: &str| {
        found
            .iter()
            .any(|key| key.0 == path && key.1 == line && key.3 == rule)
    };
    assert!(has("B.java", 3, "pmd/CollapsibleIfStatements"), "{found:?}");
    assert!(has("pmd.xml", 1, "pmd/config"), "{found:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("PMD cannot use the rule LoosePackageCoupling: "),
        "{text}"
    );
}

#[test]
fn pmd_findings_are_read_whatever_the_encoding_of_the_machine() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let (_dir, root) = demo(Some("[lint.java]\nengine = \"pmd\"\n"));
    write(
        &root,
        &[(
            "A.java",
            "class A {\n  void f() { int \u{e9}t\u{e9} = 1; }\n}\n",
        )],
    );
    let args = ["lint", "--output-format", "json", "."];
    let want = findings(&rasp(&root, &java, &args), "pmd/");
    assert!(want.iter().any(|key| key.0 == "A.java"), "{want:?}");
    for variable in ["JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS"] {
        let latin = [
            (variable, "-Dfile.encoding=ISO-8859-1"),
            ("RASP_NO_CACHE", "1"),
        ];
        let output = rasp_with(&root, &java, &args, &latin);
        assert_eq!(findings(&output, "pmd/"), want, "{variable}");
    }
}

#[test]
fn a_gradle_checkstyle_config_can_refer_to_its_own_folder() {
    let java = Path::new("no-java-here");
    let (_dir, root) = demo(None);
    let config = root.join("config/checkstyle");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("checkstyle.xml"),
        "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n<module name=\"Checker\">\n  <module name=\"SuppressionFilter\">\n    <property name=\"file\" value=\"${config_loc}/suppressions.xml\"/>\n  </module>\n  <module name=\"TreeWalker\">\n    <module name=\"MemberName\"/>\n    <module name=\"EmptyBlock\"/>\n  </module>\n</module>\n",
    )
    .unwrap();
    std::fs::write(
        config.join("suppressions.xml"),
        "<?xml version=\"1.0\"?>\n<!DOCTYPE suppressions PUBLIC \"-//Checkstyle//DTD SuppressionFilter Configuration 1.2//EN\" \"https://checkstyle.org/dtds/suppressions_1_2.dtd\">\n<suppressions>\n  <suppress checks=\"MemberName\" files=\"Box\\.java\"/>\n</suppressions>\n",
    )
    .unwrap();
    let rules: BTreeSet<(String, String)> = rasp_findings(&root, java, "checkstyle/")
        .into_iter()
        .map(|(path, _, _, rule)| (path, rule))
        .collect();
    assert_eq!(
        rules,
        BTreeSet::from([(
            "src/main/java/demo/App.java".to_owned(),
            "checkstyle/EmptyBlock".to_owned()
        )])
    );
}

const REFERS_TO_ITS_FOLDER: &str = "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n<module name=\"Checker\">\n  <module name=\"SuppressionFilter\">\n    <property name=\"file\" value=\"${config_loc}/quiet.xml\"/>\n  </module>\n  <module name=\"Header\">\n    <property name=\"headerFile\" value=\"${config_loc}/head.txt\"/>\n  </module>\n  <module name=\"TreeWalker\">\n    <module name=\"MemberName\"/>\n  </module>\n</module>\n";
const QUIET: &str = "<?xml version=\"1.0\"?>\n<!DOCTYPE suppressions PUBLIC \"-//Checkstyle//DTD SuppressionFilter Configuration 1.2//EN\" \"https://checkstyle.org/dtds/suppressions_1_2.dtd\">\n<suppressions>\n  <suppress checks=\"MemberName\" files=\"Box\\.java\"/>\n</suppressions>\n";

#[test]
fn a_gradle_checkstyle_config_refers_to_the_folder_that_the_build_sets() {
    let java = Path::new("no-java-here");
    let elsewhere = "configFile = file(\"gradle/rules/own.xml\")";
    let cases = [
        ("config/checkstyle", elsewhere.to_owned()),
        (
            "gradle/shared",
            format!("{elsewhere}\n    configDirectory = file(\"gradle/shared\")"),
        ),
        (
            "gradle/shared",
            format!("configDirectory.set(file(\"gradle/shared\"))\n    {elsewhere}"),
        ),
        ("gradle/rules", elsewhere.to_owned()),
    ];
    for (folder, block) in cases {
        let (_dir, root) = demo(None);
        let build = format!("plugins {{ id 'checkstyle' }}\ncheckstyle {{\n    {block}\n}}\n");
        let head = "package demo;\nimport java.util.List;\n";
        write(
            &root,
            &[
                ("build.gradle", &build),
                ("gradle/rules/own.xml", REFERS_TO_ITS_FOLDER),
                (&format!("{folder}/quiet.xml"), QUIET),
                (&format!("{folder}/head.txt"), head),
            ],
        );
        let rules: BTreeSet<(String, u64, String)> = rasp_findings(&root, java, "checkstyle/")
            .into_iter()
            .map(|(path, line, _, rule)| (path, line, rule))
            .collect();
        let header = |line| {
            let path = "src/main/java/demo/Box.java".to_owned();
            (path, line, "checkstyle/Header".to_owned())
        };
        assert_eq!(rules, BTreeSet::from([header(2)]), "{folder} {block}");
    }
}

#[test]
fn a_query_that_rasp_cannot_decide_runs_checkstyle() {
    let Some(official) = official("RASP_PARITY_CHECKSTYLE") else {
        return;
    };
    let rules = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN" "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker">
  <module name="TreeWalker">
    <module name="Indentation"><property name="basicOffset" value="6"/></module>
    <module name="SuppressionXpathSingleFilter">
      <property name="checks" value="Indentation"/>
      <property name="query" value="//METHOD_DEF"/>
    </module>
  </module>
</module>
"#;
    let (_dir, root) = demo(None);
    write(&root, &[("checkstyle.xml", rules)]);
    let files: Vec<String> = FILES.iter().map(|(name, _)| (*name).to_owned()).collect();
    let want = checkstyle(&official, &root, "checkstyle.xml", &files);
    assert!(!want.is_empty());
    let found = rasp(
        &root,
        &official.java,
        &["lint", "--output-format", "json", "."],
    );
    assert_same(&findings(&found, "checkstyle/"), &want);
    let shown = rasp(&root, &official.java, &["lint", "."]);
    let notes = String::from_utf8_lossy(&shown.stderr);
    assert!(notes.contains("ran the official checkstyle"), "{notes}");
}

const MISPLACED_RULES: &str = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN" "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker">
  <module name="EmptyBlock">
    <property name="tokens" value="LITERAL_IF, NOT_A_TOKEN"/>
  </module>
  <module name="TreeWalker">
    <module name="LineLength">
      <property name="max" value="60"/>
    </module>
    <module name="RegexpHeader">
      <property name="headerFile" value="missing.header"/>
    </module>
    <module name="ImportControl">
      <property name="file" value="${style.imports}"/>
    </module>
    <module name="MemberName">
      <property name="format" value="^Val"/>
      <property name="format" value="^val"/>
    </module>
    <module name="NewRuleOfTomorrow"/>
  </module>
</module>
"#;

#[test]
fn a_checkstyle_config_with_faults_runs_without_java() {
    let (_dir, root) = demo(None);
    write(&root, &[("checkstyle.xml", MISPLACED_RULES)]);
    let found: BTreeSet<(String, u64, String)> =
        rasp_findings(&root, Path::new("no-java-here"), "checkstyle/")
            .into_iter()
            .map(|(path, line, _, rule)| (path, line, rule))
            .collect();
    let of =
        |path: &str, line: u64, rule: &str| (path.to_owned(), line, format!("checkstyle/{rule}"));
    let app = "src/main/java/demo/App.java";
    let box_file = "src/main/java/demo/Box.java";
    let want = BTreeSet::from([
        of("checkstyle.xml", 5, "config"),
        of("checkstyle.xml", 11, "config"),
        of("checkstyle.xml", 14, "config"),
        of("checkstyle.xml", 21, "config"),
        of(app, 4, "EmptyBlock"),
        of(app, 4, "LineLength"),
        of(box_file, 4, "MemberName"),
        of(box_file, 5, "LineLength"),
    ]);
    assert_eq!(found, want);
}

#[test]
fn java_files_of_every_shape_are_linted_alike() {
    let plain = "package demo;\n\nclass Shape {\n    int Bad;\n    String s = \"é日本\";\n    void set(int Value) {}\n}\n";
    let files: Vec<(String, Vec<u8>)> = [
        ("plain/Shape.java", plain.to_owned()),
        ("crlf/Shape.java", plain.replace('\n', "\r\n")),
        ("bom/Shape.java", format!("\u{feff}{plain}")),
        ("no newline/Shape.java", plain.trim_end().to_owned()),
        (
            "long/Shape.java",
            format!("{plain}{}", "// line\n".repeat(60_000)),
        ),
        ("empty/Empty.java", String::new()),
        ("blank/Blank.java", "\n\n".to_owned()),
        ("broken/Broken.java", "class Broken { int Bad;".to_owned()),
    ]
    .into_iter()
    .map(|(name, text)| (name.to_owned(), text.into_bytes()))
    .collect();
    for engine in ["checkstyle", "pmd"] {
        let (_dir, root) = project(
            &files,
            Some(&format!("[lint.java]\nengine = \"{engine}\"\n")),
        );
        let output = rasp(
            &root,
            Path::new("no-java-here"),
            &["lint", "--output-format", "json", "."],
        );
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(errors.contains("Broken.java"), "{errors}");
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let rule = if engine == "checkstyle" {
            "checkstyle/ParameterName"
        } else {
            "pmd/FormalParameterNamingConventions"
        };
        let found: BTreeSet<&str> = value["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|one| one["rule"] == rule)
            .map(|one| one["path"].as_str().unwrap())
            .collect();
        let reads_marks = engine == "pmd";
        assert_eq!(errors.contains("bom/Shape.java"), !reads_marks, "{errors}");
        let want = ["bom", "crlf", "long", "no newline", "plain"];
        let want: BTreeSet<String> = want
            .iter()
            .filter(|name| reads_marks || **name != "bom")
            .map(|name| format!("{name}/Shape.java"))
            .collect();
        assert_eq!(found, want.iter().map(String::as_str).collect(), "{engine}");
    }
}

#[test]
fn checkstyle_reads_the_newest_java_syntax() {
    let (Some(java), Some(jar)) = (parity("RASP_PARITY_JAVA"), parity("RASP_PARITY_CHECKSTYLE"))
    else {
        return;
    };
    let (_dir, root) = demo(None);
    let new = "sealed interface Shape permits Dot, Pair {}\n\nrecord Dot(int x) implements Shape {\n  Dot {\n    int Wrong = 1;\n  }\n}\n\nrecord Pair(Dot a, Dot b) implements Shape {}\n\nclass Use {\n  int f(Shape s) {\n    return switch (s) {\n      case Dot(int x) when x > 3 -> x;\n      case Pair(Dot(var x), _) -> x;\n      case Dot _ -> 0;\n    };\n  }\n\n  void g() {\n    String Wrong = \"\"\"\n        é \"quoted\"\n        \"\"\";\n    try (var _ = open()) {\n      run(_ -> stop());\n    }\n  }\n}\n";
    for (folder, text) in [
        ("lf", new.to_owned()),
        ("cr lf", new.replace('\n', "\r\n")),
        ("open", new.trim_end().to_owned()),
    ] {
        write(&root, &[(&format!("{folder}/Shape.java"), &text)]);
    }
    let output = Command::new(&java)
        .arg("-jar")
        .arg(&jar)
        .args(["-c", "/google_checks.xml"])
        .args(FILES.iter().map(|(rel, _)| *rel))
        .args(["lf", "cr lf", "open"].map(|folder| format!("{folder}/Shape.java")))
        .current_dir(&root)
        .output()
        .unwrap();
    let want = printed(&root, &output);
    for folder in ["lf", "cr lf", "open"] {
        let path = format!("{folder}/Shape.java");
        let named = |line| {
            want.iter().any(|(at, row, _, rule)| {
                *at == path && *row == line && rule == "checkstyle/LocalVariableName"
            })
        };
        assert!(named(5) && named(21), "{path}: {want:?}");
    }
    let run = rasp(&root, &java, &["lint", "--output-format", "json", "."]);
    assert_eq!(findings(&run, "checkstyle/"), want);
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["summary"]["complete"], true, "{report}");
}

#[test]
fn a_java_file_with_a_byte_order_mark_is_named_because_checkstyle_refuses_it() {
    let (Some(java), Some(jar)) = (parity("RASP_PARITY_JAVA"), parity("RASP_PARITY_CHECKSTYLE"))
    else {
        return;
    };
    let (_dir, root) = demo(None);
    let plain = "class Mark {}\n";
    let marked = format!("\u{feff}{plain}");
    write(&root, &[("Mark.java", &marked), ("Plain.java", plain)]);
    let output = Command::new(&java)
        .arg("-jar")
        .arg(&jar)
        .args(["-c", "/google_checks.xml", "Mark.java"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert_ne!(output.status.code(), Some(0));
    assert!(printed(&root, &output).is_empty());
    let run = rasp(&root, &java, &["lint", "--output-format", "json", "."]);
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["summary"]["complete"], false, "{report}");
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{report}");
    let message = failed[0]["message"].as_str().unwrap();
    assert!(
        message.starts_with("checkstyle could not lint Mark.java: "),
        "{message}"
    );
    let found = incomplete(&run, "checkstyle/");
    assert!(found.iter().any(|key| key.0 == "Plain.java"), "{found:?}");
}

#[test]
fn a_config_that_goes_on_after_a_broken_file_still_names_it() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let config = |checker: &str, walker: &str| {
        format!(
            "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n<module name=\"Checker\">{checker}<module name=\"TreeWalker\">{walker}<module name=\"EmptyStatement\"/></module></module>\n"
        )
    };
    for (config, rule, reason) in [
        (
            config(
                r#"<property name="haltOnException" value="false"/>"#,
                OFFICIAL_ONLY,
            ),
            "checkstyle/Checker",
            "2:0: mismatched input '<EOF>' expecting '}'",
        ),
        (
            config(
                "",
                r#"<property name="skipFileOnJavaParseException" value="true"/>"#,
            ),
            "checkstyle/TreeWalker",
            "Java specific (TreeWalker-based) modules are skipped due to an exception during parsing - IllegalStateException occurred while parsing file ",
        ),
    ] {
        let (_dir, root) = demo(None);
        write(
            &root,
            &[
                ("checkstyle.xml", &config),
                ("a b/Good.java", "class Good {;}\n"),
                ("a b/Half.java", "class Half {\n"),
                ("a b/Next.java", "class Next {;}\n"),
            ],
        );
        let run = rasp(&root, &java, &["lint", "--output-format", "json", "a b"]);
        let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
        let found: Vec<(String, String)> = incomplete(&run, "checkstyle/")
            .into_iter()
            .map(|(path, _, _, rule)| (path, rule))
            .collect();
        let want = [
            ("a b/Good.java", "checkstyle/EmptyStatement"),
            ("a b/Half.java", rule),
            ("a b/Next.java", "checkstyle/EmptyStatement"),
        ]
        .map(|(path, rule)| (path.to_owned(), rule.to_owned()));
        assert_eq!(found, want, "{report}");
        assert_eq!(report["summary"]["complete"], false, "{report}");
        let failed = report["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 1, "{report}");
        let message = failed[0]["message"].as_str().unwrap();
        let start = format!("checkstyle could not lint a b/Half.java: {reason}");
        assert!(message.starts_with(&start), "{message}");
        assert!(!message.contains("\tat "), "{message}");
    }
}

const OWN_WORDS: &str = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN" "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker">
  <module name="RegexpSingleline">
    <property name="id" value="no-to.do 1"/>
    <property name="format" value="TODO"/>
    <property name="message" value="Leave no &quot;TODO&quot; &lt;here&gt;.&#10;Open&#9;an issue."/>
  </module>
  <module name="TreeWalker">
    <module name="EmptyStatement"><property name="severity" value="info"/></module>
    <module name="MultipleStringLiterals"/>
  </module>
</module>
"#;

fn messages(output: &std::process::Output) -> BTreeSet<(String, String)> {
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            (
                found["rule"].as_str().unwrap().to_owned(),
                found["message"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn findings_with_their_own_id_or_a_message_of_several_lines_are_kept() {
    let (Some(java), Some(jar)) = (parity("RASP_PARITY_JAVA"), parity("RASP_PARITY_CHECKSTYLE"))
    else {
        return;
    };
    let (_dir, root) = demo(None);
    let rel = "src/own words/\u{e9}/Own.java";
    let block = "\"\"\"\r\n      a\tb \u{1f600}\r\n      c\"\"\"";
    let text =
        format!("class Own {{ ; // TODO\r\n  String a = {block};\r\n  String b = {block};\r\n}}");
    let config = OWN_WORDS.replace(
        "<module name=\"TreeWalker\">",
        &format!("<module name=\"TreeWalker\">{OFFICIAL_ONLY}"),
    );
    write(&root, &[("checkstyle.xml", &config), (rel, &text)]);
    let output = Command::new(&java)
        .arg("-jar")
        .arg(&jar)
        .args(["-c", "checkstyle.xml", rel])
        .env("LC_ALL", "C.UTF-8")
        .current_dir(&root)
        .output()
        .unwrap();
    let plain = String::from_utf8(output.stdout)
        .unwrap()
        .replace('\r', "")
        .replace("<here>.\n", "<here>. ");
    let linted = rasp(&root, &java, &["lint", "--output-format", "json", rel]);
    let found = messages(&linted);
    let rules: Vec<&str> = found.iter().map(|(rule, _)| rule.as_str()).collect();
    assert_eq!(
        rules,
        [
            "checkstyle/EmptyStatement",
            "checkstyle/MultipleStringLiterals",
            "checkstyle/no-to.do 1"
        ]
    );
    for (rule, message) in &found {
        let name = rule.strip_prefix("checkstyle/").unwrap();
        assert!(
            plain.contains(&format!(": {message} [{name}]\n")),
            "{message}\n{plain}"
        );
    }
}

#[test]
fn java_is_linted_the_same_in_every_language_of_the_machine() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let clean = NAMED_RULES.replace("    <module name=\"MemberName\"/>\n", "");
    let german = clean.replacen(
        "<module name=\"TreeWalker\">",
        "<property name=\"localeLanguage\" value=\"de\"/>\n  <module name=\"TreeWalker\">",
        1,
    );
    for (config, engine) in [
        (&clean, "checkstyle"),
        (&german, "checkstyle"),
        (&clean, "pmd"),
    ] {
        let toml = format!("[lint.java]\nengine = \"{engine}\"\n");
        let (_dir, root) = demo(Some(&toml));
        write(
            &root,
            &[
                ("checkstyle.xml", config),
                (
                    "clean/Good.java",
                    "package clean;\n\n/** Good. */\npublic class Good {\n}\n",
                ),
                ("wrong/Open.java", "package wrong;\n\nclass Open {\n"),
            ],
        );
        let run = |language: &str, path: &str| {
            let output = rasp_with(
                &root,
                &java,
                &["lint", "--output-format", "json", "--no-cache", path],
                &[("JAVA_TOOL_OPTIONS", &format!("-Duser.language={language}"))],
            );
            let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            (
                messages(&output),
                report["failed"].clone(),
                report["summary"]["complete"].clone(),
            )
        };
        let (_, failed, complete) = run("de", "clean");
        assert_eq!(complete, true, "{engine}: {failed}");
        let english = run("en", ".");
        assert_eq!(english.2, false, "{engine}: {english:?}");
        let message = english.1[0]["message"].as_str().unwrap();
        assert!(
            message.starts_with(&format!("{engine} could not lint wrong/Open.java: ")),
            "{message}"
        );
        assert!(!english.0.is_empty());
        for language in ["de", "ja", "tr"] {
            assert_eq!(run(language, "."), english, "{engine} {language}");
        }
    }
}

#[test]
fn an_old_config_with_its_own_language_loses_no_more_than_without_one() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let old = NAMED_RULES
        .replace(
            "<module name=\"MemberName\"/>",
            "<module name=\"MemberName\"><property name=\"gone\" value=\"1\"/></module>\n    <module name=\"Gone\"/>",
        );
    let japanese = old.replacen(
        "<module name=\"TreeWalker\">",
        "<property name=\"localeLanguage\" value=\"ja\"/><module name=\"TreeWalker\">",
        1,
    );
    let run = |config: &str, options: &[(&str, &str)]| {
        let (_dir, root) = demo(None);
        write(&root, &[("checkstyle.xml", config)]);
        let output = rasp_with(
            &root,
            &java,
            &["lint", "--output-format", "json", "."],
            options,
        );
        let mut told = messages(&output);
        told.retain(|(rule, _)| rule == "checkstyle/config");
        (findings(&output, "checkstyle/"), told)
    };
    let want = run(&old, &[]);
    assert_eq!(want.1.len(), 2, "{want:?}");
    assert!(
        want.0
            .iter()
            .any(|found| found.3 == "checkstyle/MemberName")
    );
    assert_eq!(run(&japanese, &[]), want);
    let twice = japanese.replace(
        "<property name=\"localeLanguage\"",
        "<property name=\"localeLanguage\" value=\"fr\"/><property name=\"localeLanguage\"",
    );
    assert_eq!(run(&twice, &[]), want);
    let unset = japanese.replace("value=\"ja\"", "value=\"${lang}\"");
    assert_eq!(run(&unset, &[]), want);
    assert_eq!(run(&old, &[("_JAVA_OPTIONS", "-Duser.language=ja")]), want);
}

#[test]
fn java_files_with_odd_names_are_linted() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    for (engine, rule) in [
        ("checkstyle", "checkstyle/EmptyBlock"),
        ("pmd", "pmd/EmptyControlStatement"),
    ] {
        let (_dir, root) = demo(Some(&format!("[lint.java]\nengine = \"{engine}\"\n")));
        let text = "class T {\n  void f(int x) { if (x == 1) {} }\n}\n";
        let old = "class T {\n  void f(java.util.Enumeration enum) { if (enum.hasMoreElements()) {} }\n}\n";
        let odd = ["-d.java", "@T.java", "@old/T.java", "a & b/#x9;.java"];
        write(
            &root,
            &[
                ("checkstyle.xml", NAMED_RULES),
                ("T.java", text),
                (odd[0], text),
                (odd[1], if engine == "pmd" { old } else { text }),
                (odd[2], text),
                (odd[3], text),
                ("@Open.java", "class Open {\n"),
            ],
        );
        let output = rasp(&root, &java, &["lint", "--output-format", "json", "."]);
        let found = incomplete(&output, rule);
        for path in odd {
            let times = found.iter().filter(|found| found.0 == path).count();
            assert_eq!(times, 1, "{engine} {path}: {found:?}");
        }
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let failed = report["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 1, "{failed:?}");
        let message = failed[0]["message"].as_str().unwrap();
        assert!(
            message.starts_with(&format!("{engine} could not lint @Open.java: ")),
            "{message}"
        );
    }
}

#[test]
fn a_file_that_only_checkstyle_reads_is_linted_and_the_others_keep_their_findings() {
    let Some(official) = official("RASP_PARITY_CHECKSTYLE") else {
        return;
    };
    let names = ["End.java", "Escape.java", "Own.java", "Permits.java"];
    let (_dir, root) = demo(None);
    let before = rasp_findings(&root, Path::new("no-java-here"), "checkstyle/");
    write(
        &root,
        &[
            (names[0], "class End {\n  int Bad;\n}\n\u{1a}"),
            (names[1], "class Escape {\n  \\u0069nt Bad;\n}\n"),
            (
                names[2],
                "class Own {\n  static class record {}\n  record me;\n}\n",
            ),
            (names[3], "class permits {\n  permits me;\n}\n"),
        ],
    );
    let mut want = checkstyle(
        &official,
        &root,
        "/google_checks.xml",
        &names.map(str::to_owned),
    );
    let paths: BTreeSet<&str> = want.iter().map(|key| key.0.as_str()).collect();
    assert_eq!(paths, names.into_iter().collect());
    want.extend(before);
    let output = rasp(
        &root,
        &official.java,
        &["lint", "--output-format", "json", "."],
    );
    assert_same(&findings(&output, "checkstyle/"), &want);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["complete"], true, "{report}");
}
