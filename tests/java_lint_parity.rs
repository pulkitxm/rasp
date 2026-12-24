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
fn rule_sets_named_by_the_build_find_what_pmd_finds() {
    let Some(official) = official("RASP_PARITY_PMD") else {
        return;
    };
    let mut files = cases("pmd");
    let sources = names(&files);
    let sets = [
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
    let build = format!("pmd {{ ruleSets = ['{}'] }}\n", sets.join("', '"));
    files.push(("build.gradle".to_owned(), build.into_bytes()));
    let (_dir, root) = project(&files, Some("[lint.java]\nengine = \"pmd\"\n"));
    let want = pmd(&official, &root, &sets.join(","), &sources);
    assert!(want.len() >= 300, "{}", want.len());
    assert_same(&rasp_findings(&root, &official.java, "pmd/"), &want);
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
    assert_eq!(rasp_findings(&root, &java, "checkstyle/"), all);
    let stderr = rasp(&root, &java, &["lint", "."]).stderr;
    let stderr = String::from_utf8_lossy(&stderr);
    for want in [
        "checkstyle could not lint src/main/java/demo/Ax.java: 4:0: mismatched input",
        "checkstyle could not lint src/main/java/demo/Bad.java: 2:0: no viable alternative",
    ] {
        assert!(stderr.contains(want), "{want}\n{stderr}");
    }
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
