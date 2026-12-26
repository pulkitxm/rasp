#![cfg(unix)]

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::Command;

const JAVA: &str = r#"#!/bin/sh
if [ "$1" = -version ]; then
  cat "${0%/*}/version" >&2 2>/dev/null
  echo "[$$][warning][gc] slow"
  echo "[$$][warning][gc] slow" >&2
  exit 0
fi
if [ -n "$JAVA_IS_SHORT" ]; then
  echo "Error occurred during initialization of VM"
  echo "Could not reserve enough space for 2097152KB object heap"
  exit 1
fi
if [ -n "$JAVA_EDITS" ] && [ -e "$JAVA_EDITS" ]; then
  text=$(cat "$JAVA_EDITS")
  echo changed > "$JAVA_EDITS"
  printf '%s\n' "$text" > "$JAVA_EDITS"
fi
case "$*" in *PmdCli*) ;; *) echo '<checkstyle version="1">' ;; esac
separator=
errors=
case "$*" in *PmdCli*) printf '{"files":[' ;; esac
for file; do
  case "$*:$file" in
    *:-*|*:*.xml|*:*/checkstyle) continue ;;
    *PmdCli*.java)
      echo "$file" >> "$JAVA_LOG"
      if grep -q deep "$file"; then
        echo java.lang.StackOverflowError >&2
      elif grep -q unread "$file"; then
        errors="{\"filename\":\"$file\",\"message\":\"cannot parse\"}"
      else
        printf '%s{"filename":"%s","violations":[{"beginline":1,"begincolumn":1,"endline":1,"endcolumn":2,"description":"seen","rule":"Seen","priority":3}]}' "$separator" "$file"
        separator=,
      fi
      ;;
    *.java)
      echo "$file" >> "$JAVA_LOG"
      echo "<file name=\"$file\">"
      echo '<error line="1" column="1" severity="warning" message="seen" source="a.SeenCheck"/>'
      echo '</file>'
      if grep -q kill "$file"; then kill -9 $$; fi
      if grep -q leave "$file"; then exit 0; fi
      ;;
  esac
done
case "$*" in *PmdCli*) printf '],"processingErrors":[%s]}' "$errors" ;; *) echo '</checkstyle>' ;; esac
"#;

const CONFIG: &str = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN" "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker">
  <module name="SuppressionFilter"><property name="file" value="${config_loc}/quiet.xml"/></module>
  <module name="SuppressionXpathFilter">
    <property name="file" value="${org.checkstyle.filter.config}" default="more.xml"/>
  </module>
  <module name="MultiFileRegexpHeader"><property name="headerFiles" value="one.txt, two.txt"/></module>
  <module name="LineLength"><property name="ignorePattern" value="https://"/></module>
  <module name="org.example.OwnCheck"/>
  EXTRA
</module>
"#;

struct Project {
    dir: tempfile::TempDir,
}

const OWN_CONFIG: &str = r#"<module name="Checker"><module name="org.example.OwnCheck"/></module>
"#;

impl Project {
    fn with_own_check(files: &[(&str, &str)]) -> Self {
        let project = Self::new(files);
        project.write("project/checkstyle.xml", OWN_CONFIG);
        project
    }

    fn new(files: &[(&str, &str)]) -> Self {
        let project = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        project.write("java", JAVA);
        std::fs::set_permissions(
            project.dir.path().join("java"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        project.write("checkstyle", "one");
        project.write("pmd/bin/pmd", "one");
        project.write("pmd/bin/lib/pmd-core.jar", "one");
        project.write("pmd/bin/lib/controlsfx-11/controlsfx.jar", "one");
        for (name, text) in [
            ("src/A.java", "class A {}\n"),
            ("src/B.java", "class B {}\n"),
        ]
        .iter()
        .chain(files)
        {
            project.write(&format!("project/{name}"), text);
        }
        _ = Command::new("git")
            .args(["init", "-q"])
            .current_dir(project.root())
            .status()
            .unwrap();
        project
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("project")
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn checked(&self, env: &[(&str, &str)]) -> Vec<String> {
        let env: Vec<(&OsStr, &OsStr)> = env
            .iter()
            .map(|(name, value)| (name.as_ref(), value.as_ref()))
            .collect();
        self.checked_with(&env)
    }

    fn checked_with(&self, env: &[(&OsStr, &OsStr)]) -> Vec<String> {
        let (report, checked) = self.lint(env);
        let mut found: Vec<&str> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|found| found["rule"] == "checkstyle/Seen" || found["rule"] == "pmd/Seen")
            .filter_map(|found| found["path"].as_str())
            .collect();
        found.sort_unstable();
        assert_eq!(found, BOTH, "{report}");
        checked
    }

    fn lint(&self, env: &[(&OsStr, &OsStr)]) -> (serde_json::Value, Vec<String>) {
        let log = self.dir.path().join("java.log");
        std::fs::write(&log, "").unwrap();
        let output = self.command(env).output().unwrap();
        let mut report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        report["durationMs"] = serde_json::Value::Null;
        let mut checked: Vec<String> = std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(ToOwned::to_owned)
            .collect();
        checked.sort_unstable();
        (report, checked)
    }

    fn command(&self, env: &[(&OsStr, &OsStr)]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(["lint", "--format", "json"])
            .current_dir(self.root())
            .env_remove("GITHUB_ACTIONS")
            .env_remove("RASP_NO_CACHE")
            .env_remove("JAVA_TOOL_OPTIONS")
            .env_remove("JDK_JAVA_OPTIONS")
            .env_remove("_JAVA_OPTIONS")
            .env_remove("CLASSPATH")
            .env("RASP_CACHE_DIR", self.dir.path().join("cache"))
            .env("RASP_JAVA", self.dir.path().join("java"))
            .env("RASP_CHECKSTYLE", self.dir.path().join("checkstyle"))
            .env("RASP_PMD", self.dir.path().join("pmd/bin/pmd"))
            .env("JAVA_LOG", self.dir.path().join("java.log"))
            .envs(env.iter().copied());
        command
    }
}

const BOTH: [&str; 2] = ["src/A.java", "src/B.java"];

#[test]
fn an_unchanged_java_file_is_not_checked_again() {
    let project = Project::with_own_check(&[]);
    assert_eq!(project.checked(&[]), BOTH);
    assert_eq!(project.checked(&[]), [""; 0]);
    project.write("project/src/B.java", "class B { }\n");
    assert_eq!(project.checked(&[]), ["src/B.java"]);
    assert_eq!(project.checked(&[]), [""; 0]);
}

#[test]
fn every_input_of_checkstyle_is_part_of_the_key() {
    let extra = r#"<module name="TreeWalker"><module name="ImportControl"><property name="file" value="config/checkstyle/imports.xml"/></module></module>"#;
    let config = CONFIG.replace("EXTRA", extra);
    let project = Project::new(&[("config/checkstyle/checkstyle.xml", &config)]);
    assert_eq!(project.checked(&[]), BOTH);
    assert_eq!(project.checked(&[]), [""; 0]);
    for changed in [
        "project/config/checkstyle/quiet.xml",
        "project/more.xml",
        "project/one.txt",
        "project/two.txt",
        "project/config/checkstyle/imports.xml",
        "checkstyle",
    ] {
        project.write(changed, "changed");
        assert_eq!(project.checked(&[]), BOTH, "{changed}");
        assert!(project.checked(&[]).is_empty(), "{changed}");
    }
    let edited = config.replace("LineLength", "LineLengths");
    project.write("project/config/checkstyle/checkstyle.xml", &edited);
    assert_eq!(project.checked(&[]), BOTH);
    assert_eq!(project.checked(&[]), [""; 0]);
    assert_eq!(project.checked(&[("LC_ALL", "de_DE.UTF-8")]), BOTH);
    std::fs::remove_file(project.root().join("more.xml")).unwrap();
    assert_eq!(project.checked(&[]), BOTH);
}

fn is_kept(project: &Project, env: &[(&str, &str)]) -> bool {
    assert_eq!(project.checked(env), BOTH);
    let again = project.checked(env);
    assert!(again.is_empty() || again == BOTH, "{again:?}");
    again.is_empty()
}

#[test]
fn a_result_that_depends_on_something_unseen_is_never_kept() {
    let with = |extra: &str| CONFIG.replace("EXTRA", extra);
    let header = |value: &str| {
        with(&format!(
            r#"<module name="Header"><property name="headerFile" {value}/></module>"#
        ))
    };
    let project = Project::new(&[("checkstyle.xml", &header(r#"value="header.txt""#))]);
    assert!(is_kept(&project, &[]));
    for config in [
        header(r#"value="https://example.com/header.txt""#),
        header(r#"value="file:${config_loc}/header.txt""#),
        header(concat!("value=\"$", "{header}\"")),
        header(r#"value="a$$b.txt""#),
        header(r#"value="${user.dir}/header.txt" default="other.txt""#),
        with("").replace(
            "configuration_1_3.dtd\">",
            "configuration_1_3.dtd\" [<!ENTITY rest SYSTEM \"rest.xml\">]>",
        ),
        with("").replace(
            "PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\"",
            "SYSTEM",
        ),
        with("").replace("-//Checkstyle//DTD", "-//acme//checks"),
        with("").replace("https://checkstyle.org/dtds/", ""),
        "<module".to_owned(),
    ] {
        project.write("project/checkstyle.xml", &config);
        assert!(!is_kept(&project, &[]), "{config}");
    }
    project.write("project/checkstyle.xml", &with(""));
    assert!(is_kept(&project, &[]));
    for quiet in [
        "<!DOCTYPE s [<!ENTITY rest SYSTEM \"rest.xml\">]><s>&rest;</s>",
        r#"<!DOCTYPE s PUBLIC "-//acme//checks" "quiet.dtd"><s>&rest;</s>"#,
        r#"<suppress-xpath query="//IDENT[doc-available ('x.xml')]"/>"#,
        r#"<suppress-xpath query="//IDENT[environment-variable('X')]"/>"#,
        r#"<suppress-xpath query="let $f := doc#1 return $f('x.xml')"/>"#,
    ] {
        project.write("project/more.xml", quiet);
        assert!(!is_kept(&project, &[]), "{quiet}");
    }
}

#[test]
fn a_rule_that_looks_at_a_whole_folder_checks_every_file_again() {
    let packages = CONFIG.replace("EXTRA", r#"<module name="JavadocPackageCheck"/>"#);
    let project = Project::new(&[("checkstyle.xml", &packages)]);
    assert!(is_kept(&project, &[]));
    let source = "class B { int a = document(1); }\n";
    project.write("project/src/B.java", source);
    assert!(is_kept(&project, &[]));
    project.write("project/src/package.html", "<p>about</p>\n");
    assert!(is_kept(&project, &[]));
    project.write("project/src/more/C.java", "class C {}\n");
    let (_, checked) = project.lint(&[]);
    assert_eq!(checked, ["src/A.java", "src/B.java", "src/more/C.java"]);
    std::fs::remove_file(project.root().join("src/more/C.java")).unwrap();
    assert!(is_kept(&project, &[]));
    project.write("project/checkstyle.xml", OWN_CONFIG);
    assert!(is_kept(&project, &[]));
    let folders = OWN_CONFIG.replace(
        "</module>\n",
        "<module name=\"JavadocPackage\"/></module>\n",
    );
    project.write("project/folders.xml", &folders);
    let config = "[lint.java]\nconfig = \"folders.xml\"\n";
    project.write("project/rasp.toml", config);
    assert!(is_kept(&project, &[]));
    project.write("project/src/A.java", "class A { }\n");
    assert!(is_kept(&project, &[]));
}

#[test]
fn a_variable_java_reads_turns_the_cache_off_and_an_odd_one_does_no_harm() {
    let project = Project::with_own_check(&[]);
    assert!(is_kept(&project, &[]));
    let plain = "-Dhttps.proxyHost=127.0.0.1 -Djdk.http.auth.tunneling.disabledSchemes= -Xmx2g -XX:+UseSerialGC -XX:MaxRAMPercentage=50.0";
    for name in ["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS"] {
        assert!(is_kept(&project, &[(name, plain)]), "{name}");
        for odd in [
            "-Dorg.checkstyle.filter.config=other.xml",
            "-javaagent:a.jar",
            "@flags",
            "-XX:Flags=flags",
            "-Xmx2g '-Duser.dir=a b'",
        ] {
            assert!(!is_kept(&project, &[(name, odd)]), "{name} {odd}");
        }
    }
    assert!(!is_kept(&project, &[("CLASSPATH", "x")]));
    let odd = OsStr::from_bytes(b"\xff");
    assert!(is_kept(&project, &[]));
    assert_eq!(project.checked_with(&[("ODD".as_ref(), odd)]), [""; 0]);
    assert_eq!(project.checked_with(&[("LC_ODD".as_ref(), odd)]), BOTH);
}

#[test]
fn files_a_build_script_names_are_part_of_the_key() {
    let pom = "<project><build><plugins><plugin>
<groupId>org.apache.maven.plugins</groupId><artifactId>maven-checkstyle-plugin</artifactId>
<configuration><configLocation>rules.xml</configLocation><headerLocation>head.txt</headerLocation>
<suppressionsLocation>quiet.xml</suppressionsLocation></configuration>
</plugin></plugins></build></project>";
    let config = CONFIG.replace("EXTRA", "");
    let project = Project::new(&[
        ("pom.xml", pom),
        ("rules.xml", &config),
        ("head.txt", "one"),
        ("quiet.xml", "<suppressions/>"),
    ]);
    assert!(is_kept(&project, &[]));
    for changed in ["project/rules.xml", "project/head.txt", "project/quiet.xml"] {
        let text = std::fs::read_to_string(project.dir.path().join(changed)).unwrap();
        project.write(changed, &format!("{text}\n"));
        assert!(is_kept(&project, &[]), "{changed}");
    }
    project.write("project/other.xml", &config);
    project.write("project/rasp.toml", "[lint.java]\nconfig = \"other.xml\"\n");
    assert!(is_kept(&project, &[]));
    project.write("project/other.xml", &format!("{config}\n"));
    assert!(is_kept(&project, &[]));
    project.write("java", &format!("{JAVA}\n"));
    assert!(is_kept(&project, &[]));
}

#[test]
fn pmd_is_kept_only_while_its_whole_ruleset_is_known() {
    let engine = "[lint.java]\nengine = \"pmd\"\n";
    let own = r#"<rule name="Own" language="java" message="Own" class="org.example.OwnRule"/>"#;
    let ruleset = |rule: &str| format!("<ruleset name=\"r\">{rule}{own}</ruleset>");
    let known = ruleset(r#"<rule ref="category/java/bestpractices.xml/UnusedPrivateField"/>"#);
    let project = Project::new(&[("rasp.toml", engine), ("pmd.xml", &ruleset(""))]);
    assert!(is_kept(&project, &[]));
    project.write("project/pmd.xml", &known);
    assert!(is_kept(&project, &[]));
    project.write("project/pmd.xml", &known.replace("Private", "Local"));
    assert!(is_kept(&project, &[]));
    project.write("pmd/bin/lib/more.jar", "one");
    assert!(is_kept(&project, &[]));
    for rule in [
        r#"<rule ref="https://example.com/rules.xml"/>"#,
        r#"<rule name="n"><property name="xpath"><value>doc ('x.xml')</value></property></rule>"#,
        r#"<rule name="n"><property name="xpath"><value>doc&#40;'x.xml')</value></property></rule>"#,
        r#"<rule name="n"><property name="xpath"><value>doc<!-- c -->('x.xml')</value></property></rule>"#,
        r#"<rule ref="more.xml"/>"#,
    ] {
        project.write("project/pmd.xml", &ruleset(rule));
        assert!(!is_kept(&project, &[]), "{rule}");
    }
    project.write("project/pmd.xml", &known);
    project.write("project/other.xml", &known);
    let two = "[lint.java]\nengine = \"pmd\"\nconfig = \"pmd.xml,other.xml\"\n";
    project.write("project/rasp.toml", two);
    assert!(!is_kept(&project, &[]));
    project.write("project/rasp.toml", engine);
    project.write("pmd/bin/lib/category/java/own.xml", &known);
    assert!(!is_kept(&project, &[]));
    std::fs::remove_dir_all(project.dir.path().join("pmd/bin/lib/category")).unwrap();
    assert!(is_kept(&project, &[]));
    project.write("project/category/java/bestpractices.xml", &known);
    assert!(!is_kept(&project, &[]));
}

#[test]
fn a_result_is_not_kept_when_an_input_changed_while_java_ran() {
    let config = CONFIG.replace("EXTRA", "");
    for edited in ["checkstyle.xml", "src/A.java"] {
        let project = Project::new(&[("checkstyle.xml", &config)]);
        let path = project.root().join(edited);
        let env = [("JAVA_EDITS", path.to_str().unwrap())];
        assert!(!is_kept(&project, &env), "{edited}");
        assert!(is_kept(&project, &[]), "{edited}");
    }
}

fn findings(project: &Project, env: &[(&OsStr, &OsStr)]) -> usize {
    let (report, _) = project.lint(env);
    report["diagnostics"].as_array().unwrap().len()
}

const SHELLCHECK: &str = r#"#!/bin/sh
if [ -n "$NEW" ]; then cp "$NEW" "$OLD"; touch "$OLD.done"; fi
printf '{"comments":[]}'
"#;

const SLOW_JAVA: &str = r#"#!/bin/sh
if [ "$1" != -version ] && [ -n "$NEW" ]; then
  tries=0
  while [ ! -e "$OLD.done" ] && [ $tries -lt 200 ]; do sleep 0.05; tries=$((tries + 1)); done
fi
for arg; do
  case "$arg" in
    *.xml) config=$arg ;;
    *.java)
      if [ "$1" != -version ]; then
        echo "<file name=\"$arg\">"
        if grep -q loud "$config"; then echo '<error line="1" column="1" severity="warning" message="seen" source="a.SeenCheck"/>'; fi
        echo '</file>'
      fi
      ;;
  esac
done
if [ "$1" != -version ]; then echo '</checkstyle>'; fi
"#;

#[test]
fn a_config_chosen_while_the_run_was_going_on_is_not_mixed_up_with_the_first() {
    let pom = |name: &str| {
        format!(
            "<project><build><plugins><plugin><artifactId>maven-checkstyle-plugin</artifactId><configuration><configLocation>{name}</configLocation></configuration></plugin></plugins></build></project>"
        )
    };
    let loud = CONFIG.replace("EXTRA", "<!-- loud -->");
    let quiet = CONFIG.replace("EXTRA", "");
    for (old, first, other) in [
        ("pom.xml", Some(pom("loud.xml")), pom("quiet.xml")),
        ("checkstyle.xml", None, quiet.clone()),
    ] {
        let project = Project::new(&[
            ("run.sh", "#!/bin/sh\necho a\n"),
            ("loud.xml", &loud),
            ("quiet.xml", &quiet),
            ("config/checkstyle/checkstyle.xml", &loud),
        ]);
        project.write("java", SLOW_JAVA);
        project.write("shellcheck", SHELLCHECK);
        std::fs::set_permissions(
            project.dir.path().join("shellcheck"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        project.write("new", &other);
        let path = project.root().join(old);
        if let Some(first) = &first {
            project.write(&format!("project/{old}"), first);
        }
        let shellcheck = project.dir.path().join("shellcheck");
        let new = project.dir.path().join("new");
        let shellcheck = ("RASP_SHELLCHECK".as_ref(), shellcheck.as_os_str());
        _ = findings(
            &project,
            &[
                shellcheck,
                ("NEW".as_ref(), new.as_os_str()),
                ("OLD".as_ref(), path.as_os_str()),
            ],
        );
        match &first {
            Some(first) => project.write(&format!("project/{old}"), first),
            None => std::fs::remove_file(&path).unwrap(),
        }
        assert_eq!(findings(&project, &[shellcheck]), 2, "{old}");
        assert_eq!(findings(&project, &[shellcheck]), 2, "{old}");
    }
}

#[test]
fn a_java_that_ends_too_early_leaves_no_file_clean() {
    let project = Project::with_own_check(&[("src/A.java", "kill")]);
    for _ in 0..2 {
        let (report, checked) = project.lint(&[]);
        let failed = report["failed"].to_string();
        assert!(
            failed.contains("checkstyle could not lint src/A.java"),
            "{failed}"
        );
        assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
        assert_eq!(report["diagnostics"][0]["path"], "src/B.java");
        assert!(checked.contains(&"src/A.java".to_owned()));
    }
    project.write("project/src/A.java", "leave");
    for _ in 0..2 {
        let (report, _) = project.lint(&[]);
        let failed = report["failed"].to_string();
        assert!(failed.contains("checkstyle failed"), "{report}");
    }
}

#[test]
fn a_java_that_never_starts_leaves_no_file_clean() {
    let project = Project::with_own_check(&[]);
    for _ in 0..2 {
        let (report, _) =
            project.lint(&["JAVA_IS_SHORT".as_ref()].map(|name| (name, "1".as_ref())));
        assert!(
            report["failed"].to_string().contains("checkstyle failed"),
            "{report}"
        );
        assert_eq!(report["summary"]["complete"], false, "{report}");
    }
    assert_eq!(project.checked(&[]), BOTH);
}

#[test]
fn another_java_behind_the_same_launcher_checks_again() {
    let project = Project::with_own_check(&[]);
    project.write("version", "21\n");
    assert!(is_kept(&project, &[]));
    project.write("version", "25\n");
    assert!(is_kept(&project, &[]));
}

#[test]
fn a_file_pmd_could_not_check_is_named_on_every_run() {
    let project = Project::new(&[
        ("rasp.toml", "[lint.java]\nengine = \"pmd\"\n"),
        (
            "pmd.xml",
            r#"<ruleset name="r"><rule name="Own" language="java" message="Own" class="org.example.OwnRule"/></ruleset>"#,
        ),
        ("src/C.java", "unread\n"),
        ("src/D.java", "deep\n"),
    ]);
    let (first, _) = project.lint(&[]);
    let failed = first["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 2, "{first}");
    for name in ["src/C.java", "src/D.java"] {
        assert!(first["failed"].to_string().contains(name), "{first}");
    }
    assert!(
        first.to_string().contains("pmd/processing-error"),
        "{first}"
    );
    let (second, checked) = project.lint(&[]);
    assert_eq!(first, second);
    assert_eq!(checked.last().unwrap(), "src/D.java");
    assert!(!checked.iter().any(|file| BOTH.contains(&file.as_str())));
}
