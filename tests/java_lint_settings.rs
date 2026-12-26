use std::path::{Path, PathBuf};
use std::process::Command;

const RULES: &str = "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n<module name=\"Checker\"><property name=\"severity\" value=\"warning\"/><module name=\"LineLength\"><property name=\"max\" value=\"${line.max}\"/></module><module name=\"TreeWalker\"><module name=\"EmptyBlock\"/></module></module>\n";

const JAVA: &str = "package demo;\n\nclass App {\n    void run(int x) {\n        if (x == 1) {}\n        String text = \"0123456789\";\n    }\n}\n";

const MAIN: &str = "src/main/java/demo/App.java";
const GENERATED: &str = "src/main/java/demo/gen/App.java";

struct Run {
    findings: Vec<(String, String, String)>,
    warnings: Vec<String>,
}

fn java() -> Option<PathBuf> {
    let path = std::env::var_os("RASP_PARITY_JAVA").map(PathBuf::from);
    assert!(
        path.is_some() || std::env::var_os("CI").is_none(),
        "RASP_PARITY_JAVA must point at Java in CI"
    );
    path
}

fn lint(java: &Path, files: &[(&str, &str)]) -> Run {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let all = [
        ("config/checkstyle/checkstyle.xml", RULES),
        (MAIN, JAVA),
        (GENERATED, JAVA),
    ];
    for (rel, text) in all.iter().chain(files) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(&root)
        .env("RASP_JAVA", java)
        .env_remove("RASP_CHECKSTYLE")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {stderr}"));
    let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_owned();
    let mut findings: Vec<_> = value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|found| !text(&found["rule"]).starts_with("ktlint/"))
        .map(|found| {
            (
                text(&found["path"]).replace('\\', "/"),
                text(&found["rule"]),
                text(&found["severity"]),
            )
        })
        .collect();
    findings.sort();
    Run {
        findings,
        warnings: stderr
            .lines()
            .filter(|line| line.contains(" for ") || line.contains("names the Checkstyle rules"))
            .map(str::to_owned)
            .collect(),
    }
}

fn found(path: &str, rule: &str, severity: &str) -> (String, String, String) {
    (
        path.to_owned(),
        format!("checkstyle/{rule}"),
        severity.to_owned(),
    )
}

fn pom(settings: &str) -> String {
    format!(
        "<project><groupId>demo</groupId><artifactId>root</artifactId><properties><max>30</max></properties><build><plugins><plugin><artifactId>maven-checkstyle-plugin</artifactId>{settings}</plugin></plugins></build></project>\n"
    )
}

const LOCATION: &str = "<configLocation>config/checkstyle/checkstyle.xml</configLocation>";

#[test]
fn the_settings_of_the_maven_plugin_are_followed() {
    let Some(java) = java() else {
        return;
    };
    let expansion = "<propertyExpansion>\n  line.max=${max}\n  checkstyle.cache.file=${project.build.directory}/x\n</propertyExpansion>";
    let run = lint(
        &java,
        &[(
            "pom.xml",
            &pom(&format!(
                "<configuration>{LOCATION}{expansion}<excludes>**/gen/**, other/*.java</excludes><violationSeverity>warning</violationSeverity></configuration>"
            )),
        )],
    );
    assert_eq!(
        run.findings,
        [
            found(MAIN, "EmptyBlock", "error"),
            found(MAIN, "LineLength", "error")
        ]
    );
    assert_eq!(run.warnings, Vec::<String>::new());

    let run = lint(
        &java,
        &[(
            "pom.xml",
            &pom(&format!(
                "<executions><execution><configuration>{LOCATION}{expansion}<excludes>demo/gen/</excludes><violationIgnore>LineLength,javadoc</violationIgnore><skip>true</skip><includes>**/*.java</includes></configuration></execution></executions>"
            )),
        )],
    );
    assert_eq!(run.findings, [found(MAIN, "EmptyBlock", "warn")]);
    assert_eq!(
        run.warnings,
        [
            "warning: pom.xml sets `skip`, `violationIgnore` for Checkstyle, which rasp does not follow"
        ]
    );
}

#[test]
fn settings_that_differ_between_executions_are_named() {
    let Some(java) = java() else {
        return;
    };
    let run = lint(
        &java,
        &[(
            "pom.xml",
            &pom(&format!(
                "<configuration>{LOCATION}<propertyExpansion>line.max=200</propertyExpansion></configuration><executions><execution><id>a</id><configuration><excludes>**/gen/**</excludes></configuration></execution><execution><id>b</id><configuration><skip>false</skip></configuration></execution></executions>"
            )),
        )],
    );
    assert_eq!(
        run.findings,
        [
            found(MAIN, "EmptyBlock", "warn"),
            found(GENERATED, "EmptyBlock", "warn")
        ]
    );
    assert_eq!(run.warnings.len(), 1, "{:?}", run.warnings);
    assert!(run.warnings[0].contains("`excludes`"), "{:?}", run.warnings);
}

#[test]
fn the_settings_of_the_gradle_plugin_are_followed() {
    let Some(java) = java() else {
        return;
    };
    for (name, build) in [
        (
            "build.gradle",
            "plugins { id 'checkstyle' }\ncheckstyle {\n  maxWarnings = 0\n  configProperties = ['line.max': 30, other: \"$rootDir/x\"]\n}\ntasks.withType(Checkstyle) {\n  exclude '**/gen/**'\n}\n",
        ),
        (
            "build.gradle.kts",
            "plugins { checkstyle }\ncheckstyle {\n  maxWarnings = 0\n  configProperties = mapOf(\"line.max\" to \"30\")\n}\ntasks.withType<Checkstyle>().configureEach {\n  exclude(\"**/gen/**\", \"**/x/**\")\n}\n",
        ),
    ] {
        let run = lint(&java, &[(name, build)]);
        assert_eq!(
            run.findings,
            [
                found(MAIN, "EmptyBlock", "error"),
                found(MAIN, "LineLength", "error")
            ],
            "{name}"
        );
        assert_eq!(run.warnings, Vec::<String>::new(), "{name}");
    }
    let run = lint(
        &java,
        &[(
            "build.gradle",
            "checkstyle {\n  maxWarnings = 7\n  configProperties = ['line.max': '200', 'a': name]\n  sourceSets = [sourceSets.main]\n  ignoreFailures = false\n}\ncheckstyleMain { exclude '**/gen/**' }\n",
        )],
    );
    assert_eq!(run.findings.len(), 2, "{:?}", run.findings);
    assert_eq!(
        run.warnings,
        [
            "warning: build.gradle sets `configProperties`, `exclude`, `maxWarnings`, `sourceSets` for Checkstyle, which rasp does not follow"
        ]
    );
}

#[test]
fn the_settings_of_the_pmd_plugins_are_followed() {
    let Some(java) = java() else {
        return;
    };
    let engine = ("rasp.toml", "[lint.java]\nengine = \"pmd\"\n");
    let rules = "<configuration><rulesets><ruleset>/category/java/codestyle.xml</ruleset></rulesets><excludes><exclude>**/gen/*.java</exclude></excludes><failurePriority>2</failurePriority></configuration>";
    let pom = pom(rules).replace("checkstyle", "pmd");
    let gradle = "plugins { id 'pmd' }\npmd {\n  ruleSets = ['category/java/codestyle.xml']\n  maxFailures = 3\n}\ntasks.withType(Pmd) { exclude '**/gen/*.java' }\n";
    for (name, text, unread) in [
        ("pom.xml", pom.as_str(), "failurePriority"),
        ("build.gradle", gradle, "maxFailures"),
    ] {
        let run = lint(&java, &[engine, (name, text)]);
        assert!(!run.findings.is_empty(), "{name}: {:?}", run.warnings);
        assert!(
            run.findings.iter().all(|(path, _, _)| path == MAIN),
            "{name}: {:?}",
            run.findings
        );
        assert_eq!(
            run.warnings,
            [format!(
                "warning: {name} sets `{unread}` for PMD, which rasp does not follow"
            )]
        );
    }
}

const SAME: &str = "checkstyle {\n  configProperties = ['line.max': '200']\n}\n";

fn seen(run: &Run) -> (usize, usize, String) {
    let errors = run.findings.iter().filter(|found| found.2 == "error");
    let named: Vec<&str> = run
        .warnings
        .iter()
        .flat_map(|line| line.split('`').skip(1).step_by(2))
        .collect();
    (run.findings.len(), errors.count(), named.join(" "))
}

#[test]
fn gradle_settings_that_do_not_hold_for_every_file_are_named_and_hide_nothing() {
    let Some(java) = java() else {
        return;
    };
    let cases = [
        (
            "project(':legacy') {\n  tasks.withType(Checkstyle) {\n    exclude '**'\n  }\n}\n",
            2,
            0,
            "exclude",
        ),
        (
            "checkstyleIntegrationTest {\n  exclude '**/gen/**'\n}\n",
            2,
            0,
            "exclude",
        ),
        (
            "tasks.withType(Checkstyle) {\n  if (project.hasProperty('quick')) {\n    exclude '**/demo/**'\n  }\n}\n",
            2,
            0,
            "exclude",
        ),
        (
            "tasks.withType(Checkstyle) {\n  if (quick) exclude '**/demo/**'\n}\n",
            2,
            0,
            "exclude",
        ),
        (
            "tasks.withType(Checkstyle) {\n  exclude '**/{generated,gen}/**'\n}\n",
            2,
            0,
            "exclude",
        ),
        (
            "checkstyleTest {\n  maxWarnings = 0\n  configProperties = ['line.max': 1]\n}\n",
            2,
            0,
            "configProperties maxWarnings",
        ),
        (
            "pluginManager.withPlugin('checkstyle') {\n  jar {\n    exclude '**/gen/**'\n  }\n}\n",
            2,
            0,
            "",
        ),
        (
            "tasks.register('checkstyleZip', Zip) {\n  exclude '**/gen/**'\n}\n",
            2,
            0,
            "",
        ),
        (
            "configurations {\n  checkstyle {\n    exclude group: 'x'\n  }\n}\ndependencies {\n  checkstyle('com.x:checkstyle:1') {\n    exclude group: 'x'\n  }\n}\n",
            2,
            0,
            "",
        ),
        (
            "tasks.withType(Checkstyle) {\n  reports {\n    xml.enabled = false\n    html.enabled = true\n  }\n}\n",
            2,
            0,
            "",
        ),
        (
            "checkstyle {\n  maxWarnings = Integer.MAX_VALUE\n  ignoreFailures false\n}\n",
            2,
            0,
            "",
        ),
        (
            "checkstyle {\n  maxWarnings = 0\n  ignoreFailures = true\n}\n",
            2,
            0,
            "ignoreFailures maxWarnings",
        ),
        (
            "checkstyle {\n  ignoreFailures true\n}\n",
            2,
            0,
            "ignoreFailures",
        ),
        (
            "checkstyleTest.enabled = false\ncheckstyle.maxWarnings = 0\n",
            2,
            0,
            "enabled maxWarnings",
        ),
        (
            "tasks.withType(Checkstyle) {\n  setExcludes(['**/gen/**'])\n}\n",
            2,
            0,
            "setExcludes",
        ),
        (
            "tasks.withType(Checkstyle) {\n  exclude 'demo/gen'\n}\n",
            1,
            0,
            "",
        ),
        (
            "allprojects {\n  tasks\n    .withType(Checkstyle)\n    .configureEach {\n      exclude '**/gen/**'\n    }\n}\n",
            1,
            0,
            "",
        ),
        ("checkstyle {\n  maxWarnings 0\n}\n", 2, 2, ""),
        (
            "project(':legacy').pluginManager.withPlugin('checkstyle') {\n  tasks.withType(Checkstyle) {\n    exclude '**/gen/**'\n  }\n}\n",
            2,
            0,
            "exclude",
        ),
        (
            "tasks.withType(Checkstyle)\n  .matching { it.name == 'checkstyleTest' }\n  .configureEach {\n    exclude '**/demo/**'\n  }\n",
            2,
            0,
            "exclude",
        ),
        (
            "if (project.hasProperty('quick'))\n  tasks.withType(Checkstyle) {\n    exclude '**/demo/**'\n  }\n",
            2,
            0,
            "exclude",
        ),
        (
            "tasks.withType(Checkstyle) {\n  if (quick)\n    exclude '**/demo/**'\n}\n",
            2,
            0,
            "exclude",
        ),
        (
            "tasks.withType(Checkstyle) {\n  if (it.name == 'checkstyleMain') return\n  exclude '**'\n}\n",
            2,
            0,
            "exclude",
        ),
        (
            "tasks.withType(Checkstyle) { t ->\n  t.exclude '**/gen/**'\n}\n",
            1,
            0,
            "",
        ),
        (
            "checkstyleMain {\n  configProperties = ['line.max': 30]\n}\n",
            2,
            0,
            "configProperties",
        ),
        (
            "checkstyle {\n  maxWarnings = 0\n}\ncheckstyleTest {\n  maxWarnings = 100\n}\n",
            2,
            0,
            "maxWarnings",
        ),
        (
            "checkstyleTest {\n  configFile = file('config/checkstyle/lax.xml')\n}\n",
            2,
            0,
            "configFile",
        ),
        (
            "checkstyle {\n  maxWarnings = 0\n  config = resources.text.fromUri('https://example.org/y.xml')\n}\n",
            2,
            0,
            "config maxWarnings",
        ),
        (
            "checkstyle {\n  maxWarnings = 0\n  configFile = rulesFile\n}\n",
            2,
            0,
            "maxWarnings",
        ),
        (
            "tasks.getByName('checkstyleTest').enabled = false\ntasks['checkstyleMain'].exclude 'a'\ntasks.withType(Checkstyle)*.maxWarnings = 5\n",
            2,
            0,
            "enabled exclude maxWarnings",
        ),
        (
            "tasks.matching { it.name.startsWith('checkstyle') }.configureEach {\n  enabled = false\n}\n",
            2,
            0,
            "enabled",
        ),
        (
            "tasks.named('checkstyleTest') {\n  onlyIf { false }\n}\n",
            2,
            0,
            "onlyIf",
        ),
        (
            "processResources {\n  from('config/checkstyle') {\n    include '*.xml'\n  }\n}\nif (project.hasProperty('checkstyle')) {\n  jar {\n    exclude 'META-INF/**'\n  }\n}\n",
            2,
            0,
            "",
        ),
    ];
    for (text, findings, errors, named) in cases {
        for text in [
            format!("{SAME}{text}"),
            format!("{SAME}{text}").replace('\n', "\r\n"),
        ] {
            let run = lint(&java, &[("build.gradle", &text)]);
            assert_eq!(seen(&run), (findings, errors, named.to_owned()), "{text}");
        }
    }
}

#[test]
fn settings_in_other_gradle_scripts_are_followed_or_named() {
    let Some(java) = java() else {
        return;
    };
    let exclude = "tasks.withType(Checkstyle) {\n  exclude '**/gen/**'\n}\n";
    let applied = format!("apply from: 'gradle/quality.gradle'\n{SAME}");
    let run = lint(
        &java,
        &[
            ("build.gradle", &applied),
            ("gradle/quality.gradle", exclude),
        ],
    );
    assert_eq!(seen(&run), (1, 0, String::new()));
    let run = lint(
        &java,
        &[("build.gradle", SAME), ("gradle/quality.gradle", exclude)],
    );
    assert_eq!(seen(&run), (2, 0, "exclude".to_owned()));
    let run = lint(
        &java,
        &[
            ("build.gradle", SAME),
            (
                "src/main/build.gradle",
                "checkstyle {\n  maxErrors = 3\n}\n",
            ),
        ],
    );
    assert_eq!(seen(&run), (2, 0, "maxErrors".to_owned()));
}

#[test]
fn maven_settings_that_the_check_does_not_use_hide_nothing() {
    let Some(java) = java() else {
        return;
    };
    let own = format!("{LOCATION}<propertyExpansion><![CDATA[line.max=200]]></propertyExpansion>");
    let plugin = |settings: &str| {
        format!("<plugin><artifactId>maven-checkstyle-plugin</artifactId>{settings}</plugin>")
    };
    let all = "<configuration><excludes>**/*.java</excludes></configuration>";
    let project = |build: &str, rest: &str| {
        format!("<project>{rest}<build><plugins>{build}</plugins></build></project>\n")
    };
    let main = plugin(&format!("<configuration>{own}</configuration>"));
    let with = |more: &str| {
        project(
            &plugin(&format!("<configuration>{own}{more}</configuration>")),
            "",
        )
    };
    let runs = |more: &str| {
        project(
            &plugin(&format!(
                "<configuration>{own}</configuration><executions>{more}</executions>"
            )),
            "",
        )
    };
    let profile = |active: &str| {
        let inner = plugin(all);
        project(
            &main,
            &format!(
                "<profiles><profile>{active}<build><plugins>{inner}</plugins></build></profile></profiles>"
            ),
        )
    };
    let on = "<activation><activeByDefault>true</activeByDefault></activation>";
    let property = "<properties><checkstyle.excludes>**/gen/**</checkstyle.excludes><checkstyle.skip>true</checkstyle.skip></properties>";
    for (pom, findings, errors, named) in [
        (profile(""), 2, 0, ""),
        (profile(on), 2, 0, "excludes"),
        (
            project(
                &main,
                &format!("<reporting><plugins>{}</plugins></reporting>", plugin(all)),
            ),
            2,
            0,
            "",
        ),
        (
            runs(&format!(
                "<execution><id>a</id></execution><execution><id>b</id>{all}</execution>"
            )),
            2,
            0,
            "excludes",
        ),
        (
            runs(&format!(
                "<execution><id>a</id><phase>none</phase>{all}</execution>"
            )),
            2,
            0,
            "",
        ),
        (
            runs(&format!("<execution><id>a</id>{all}</execution>")),
            0,
            0,
            "",
        ),
        (project(&main, property), 1, 0, "skip"),
        (
            with("<excludes combine.children=\"append\">**/gen/**</excludes>"),
            1,
            0,
            "",
        ),
        (
            with("<excludes>%regex[.*gen.*]</excludes>"),
            2,
            0,
            "excludes",
        ),
        (
            with("<violationSeverity>warning</violationSeverity>"),
            2,
            2,
            "",
        ),
        (
            with(
                "<violationSeverity>warning</violationSeverity><failOnViolation>false</failOnViolation>",
            ),
            2,
            0,
            "failOnViolation violationSeverity",
        ),
        (
            with(
                "<violationSeverity>warning</violationSeverity><maxAllowedViolations>9</maxAllowedViolations>",
            ),
            2,
            0,
            "maxAllowedViolations violationSeverity",
        ),
        (
            with("<failOnViolation>\n true\n </failOnViolation>"),
            2,
            0,
            "",
        ),
        (
            with("").replace(
                "<configuration>",
                "<configuration combine.self=\"override\">",
            ),
            2,
            0,
            "",
        ),
    ] {
        let run = lint(&java, &[("pom.xml", &pom)]);
        assert_eq!(seen(&run), (findings, errors, named.to_owned()), "{pom}");
    }
    let inline = with(
        "<checkstyleRules><module name=\"Checker\"><module name=\"TreeWalker\"><module name=\"FinalClass\"/></module></module></checkstyleRules>",
    );
    let run = lint(&java, &[("pom.xml", &inline)]);
    assert_eq!(seen(&run), (2, 0, "checkstyleRules".to_owned()));
    let tests = with("<includeTestSourceDirectory>false</includeTestSourceDirectory>");
    let run = lint(
        &java,
        &[("pom.xml", &tests), ("src/test/java/demo/T.java", JAVA)],
    );
    assert_eq!(seen(&run), (2, 0, String::new()));
}

#[test]
fn the_severity_of_rules_that_the_project_did_not_choose_is_kept() {
    let Some(java) = java() else {
        return;
    };
    let gone = "<configuration><configLocation>gone/rules.xml</configLocation><violationSeverity>warning</violationSeverity></configuration>";
    let fixed = RULES.replace("${line.max}", "200");
    let other = ("config/checkstyle/checkstyle.xml", fixed.as_str());
    let run = lint(&java, &[other, ("pom.xml", &pom(gone))]);
    assert_eq!(run.findings.len(), 2, "{:?}", run.findings);
    assert!(
        run.findings.iter().all(|found| found.2 == "warn"),
        "{:?}",
        run.findings
    );
    let info = RULES.replace("value=\"warning\"", "value=\"info\"");
    let severe = |level: &str| {
        pom(&format!(
            "<configuration>{LOCATION}<propertyExpansion>line.max=200</propertyExpansion><violationSeverity>{level}</violationSeverity></configuration>"
        ))
    };
    for (level, errors) in [("warning", 0), ("info", 2)] {
        let rules = ("config/checkstyle/checkstyle.xml", info.as_str());
        let run = lint(&java, &[rules, ("pom.xml", &severe(level))]);
        assert_eq!(seen(&run).1, errors, "{level}: {:?}", run.findings);
    }
}

#[test]
fn a_script_that_is_applied_only_sometimes_is_named() {
    let Some(java) = java() else {
        return;
    };
    let exclude = (
        "gradle/quality.gradle",
        "tasks.withType(Checkstyle) {\n  exclude '**/gen/**'\n}\n",
    );
    for apply in [
        "/*\napply from: 'gradle/quality.gradle'\n*/\n",
        "if (project.hasProperty('quick')) {\n  apply from: 'gradle/quality.gradle'\n}\n",
        "if (project.hasProperty('quick'))\n  apply from: 'gradle/quality.gradle'\n",
        "project(':legacy') {\n  apply from: 'gradle/quality.gradle'\n}\n",
        "apply from: 'gradle/no-quality.gradle'\n",
    ] {
        let build = format!("{SAME}{apply}");
        let run = lint(&java, &[("build.gradle", &build), exclude]);
        assert_eq!(seen(&run), (2, 0, "exclude".to_owned()), "{apply}");
    }
}

#[test]
fn settings_of_the_root_do_not_hold_for_modules_that_differ() {
    let Some(java) = java() else {
        return;
    };
    let module = ("a/src/main/java/demo/gen/B.java", JAVA);
    let include = ("settings.gradle", "include 'a'\n");
    let exclude = "tasks.withType(Checkstyle) {\n  exclude '**/gen/**'\n}\n";
    let alone = format!("{SAME}{exclude}");
    let shared = format!("allprojects {{\n{SAME}{exclude}}}\n");
    let run = lint(&java, &[include, module, ("build.gradle", &alone)]);
    assert_eq!(seen(&run).2, "configProperties exclude");
    let run = lint(&java, &[include, module, ("build.gradle", &shared)]);
    assert_eq!(seen(&run), (1, 0, String::new()));
    let own = (
        "a/build.gradle",
        "checkstyle {\n  configFile = rootProject.file('config/checkstyle/checkstyle.xml')\n}\n",
    );
    let run = lint(&java, &[include, module, own, ("build.gradle", &shared)]);
    assert_eq!(seen(&run), (1, 0, String::new()));
    let own = (
        "a/build.gradle",
        "checkstyle {\n  configFile = file('own.xml')\n}\n",
    );
    let run = lint(&java, &[include, module, own, ("build.gradle", &shared)]);
    assert_eq!(seen(&run), (1, 0, "configFile".to_owned()));

    let parent =
        "<!-- <parent> --><parent><groupId>demo</groupId><artifactId>root</artifactId></parent>";
    let plugin = |settings: &str| {
        format!(
            "<project>{parent}<build><plugins><plugin><artifactId>maven-checkstyle-plugin</artifactId><configuration>{settings}</configuration></plugin></plugins></build></project>\n"
        )
    };
    let root = pom(&format!(
        "<configuration>{LOCATION}<propertyExpansion>line.max=200</propertyExpansion><excludes>**/gen/**</excludes><violationSeverity>warning</violationSeverity><includeTestSourceDirectory>false</includeTestSourceDirectory></configuration>"
    ));
    let tests = ("a/src/test/java/demo/T.java", JAVA);
    let property = "<project><parent><groupId>demo</groupId><artifactId>root</artifactId><relativePath>..</relativePath></parent><properties><checkstyle.excludes>**/foo/**</checkstyle.excludes></properties></project>\n";
    for (own, findings, errors, named) in [
        (plugin("<skip>false</skip>"), 1, 1, ""),
        (
            plugin("<includeTestSourceDirectory>true</includeTestSourceDirectory>"),
            2,
            2,
            "",
        ),
        (plugin("<excludes>**/foo/**</excludes>"), 2, 2, "excludes"),
        (property.to_owned(), 2, 2, "excludes"),
        (
            plugin("<failOnViolation>false</failOnViolation>"),
            1,
            1,
            "failOnViolation",
        ),
    ] {
        let run = lint(
            &java,
            &[module, tests, ("pom.xml", &root), ("a/pom.xml", &own)],
        );
        assert_eq!(
            seen(&run),
            (findings, errors, named.to_owned()),
            "{own}: {:?}",
            run.findings
        );
    }
}

#[test]
fn values_of_a_pom_are_read_as_maven_reads_them() {
    let Some(java) = java() else {
        return;
    };
    let lines = "<propertyExpansion>line.max=200<!-- all -->\nfoo=x</propertyExpansion>";
    let letters = "<propertyExpansion>line.max=2&#48;0</propertyExpansion>";
    for text in [lines, letters] {
        let run = lint(
            &java,
            &[(
                "pom.xml",
                &pom(&format!("<configuration>{LOCATION}{text}</configuration>")),
            )],
        );
        assert_eq!(seen(&run), (2, 0, String::new()), "{text}");
    }
    let alone = pom(&format!(
        "<configuration>{LOCATION}{lines}<excludes>**/gen/**</excludes></configuration><executions><execution><id>a</id><configuration combine.self=\"override\">{LOCATION}{lines}</configuration></execution></executions>"
    ));
    let run = lint(&java, &[("pom.xml", &alone)]);
    assert_eq!(seen(&run), (2, 0, String::new()));
}

#[test]
fn a_build_below_the_root_keeps_its_own_findings() {
    let Some(java) = java() else {
        return;
    };
    let module = ("a/src/main/java/demo/gen/B.java", JAVA);
    let exclude = "tasks.withType(Checkstyle) {\n  exclude '**/gen/**'\n}\n";
    let shared = format!("allprojects {{\n{SAME}{exclude}}}\n");
    let alone = format!("{SAME}{exclude}");
    let plain = ("a/build.gradle", "plugins { id 'checkstyle' }\n");
    let settings = ("a/settings.gradle", "rootProject.name = 'a'\n");
    let include = ("settings.gradle", "include 'b'\n");
    for files in [
        vec![("build.gradle", alone.as_str()), plain, settings],
        vec![("build.gradle", alone.as_str()), plain],
        vec![("build.gradle", shared.as_str()), include, plain, settings],
        vec![("build.gradle", shared.as_str()), include, plain],
        vec![
            ("build.gradle", shared.as_str()),
            include,
            ("a/pom.xml", "<project/>\n"),
        ],
    ] {
        let files: Vec<_> = files.into_iter().chain([module]).collect();
        let run = lint(&java, &files);
        let below = run.findings.iter().filter(|found| found.0 == module.0);
        assert!(below.count() > 0, "{files:?}: {:?}", run.findings);
        assert!(run.findings.iter().all(|found| found.0 != GENERATED));
    }
    let include = ("settings.gradle", "include 'a'\n");
    let run = lint(
        &java,
        &[("build.gradle", &shared), include, plain, settings, module],
    );
    assert!(
        run.findings.iter().all(|found| found.0 != module.0),
        "{:?}",
        run.findings
    );
    for text in [
        "apply from: 'modules.gradle'\n",
        "['a'].each { include \":${it}\" }\n",
        "['a'].each(this.&include)\n",
        "rootProject.name = 'include-me'\n['a'].each { name -> include name }\n",
    ] {
        let include = ("settings.gradle", text);
        let run = lint(&java, &[("build.gradle", &shared), include, plain, module]);
        assert!(run.findings.iter().any(|found| found.0 == module.0));
        assert!(
            run.warnings.join("\n").contains("does not follow in a:"),
            "{:?}",
            run.warnings
        );
    }
    let root = pom(&format!(
        "<configuration>{LOCATION}<propertyExpansion>line.max=200</propertyExpansion><excludes>**/gen/**</excludes><violationSeverity>warning</violationSeverity></configuration>"
    ));
    for own in [
        "<project><artifactId>a</artifactId></project>\n",
        "<project><parent><artifactId>other</artifactId><relativePath/></parent></project>\n",
        "<project><parent><groupId>org.springframework.boot</groupId><artifactId>spring-boot-starter-parent</artifactId></parent></project>\n",
        "<project><parent><groupId>other</groupId><artifactId>root</artifactId></parent></project>\n",
        "<project><!-- <parent><groupId>demo</groupId><artifactId>root</artifactId></parent> --></project>\n",
    ] {
        let gradle = ("a/build.gradle", "plugins { id 'checkstyle' }\n");
        let build = if own.contains("other") {
            gradle
        } else {
            ("a/pom.xml", own)
        };
        for build in [build, ("a/pom.xml", own)] {
            let run = lint(&java, &[module, ("pom.xml", &root), build]);
            let below: Vec<_> = run
                .findings
                .iter()
                .filter(|found| found.0 == module.0)
                .collect();
            assert!(!below.is_empty(), "{own}");
            assert!(below.iter().all(|found| found.2 == "warn"), "{below:?}");
        }
    }
}

#[test]
fn a_setting_that_changes_nothing_keeps_the_severity_of_the_root() {
    let Some(java) = java() else {
        return;
    };
    let module = ("a/src/main/java/demo/B.java", JAVA);
    let include = ("settings.gradle", "include 'a'\n");
    let shared = "allprojects {\n  checkstyle {\n    maxWarnings = 0\n    configProperties = ['line.max': '200']\n  }\n}\n";
    let own = (
        "a/build.gradle",
        "checkstyle {\n  ignoreFailures = false\n}\n",
    );
    let run = lint(&java, &[module, include, own, ("build.gradle", shared)]);
    assert_eq!(seen(&run), (3, 3, String::new()));
    let wrapped = format!(
        "allprojects {{\n{SAME}  plugins.withId('com.android.library') {{\n    tasks.withType(Checkstyle) {{\n      exclude '**/gen/**'\n    }}\n  }}\n}}\n"
    );
    let run = lint(&java, &[("build.gradle", &wrapped)]);
    assert_eq!(seen(&run), (2, 0, "exclude".to_owned()));
}

#[test]
fn rules_with_a_name_like_a_task_are_still_used() {
    let Some(java) = java() else {
        return;
    };
    let rules = RULES
        .replace("EmptyBlock", "NeedBraces")
        .replace("${line.max}", "200");
    for build in [
        "checkstyle {\n  configFile = file('config/checkstyleRules.xml')\n}\n",
        "checkstyle { configFile = file('config/checkstyleRules.xml'); toolVersion = checkstyleVersion }\n",
        "checkstyle {\n  configFile = file('config/checkstyleRules.xml')\n}\ncheckstyleMain.dependsOn 'x'\n",
        "def checkstyleConfig = resources.text.fromFile('config/checkstyleRules.xml')\ncheckstyle { config = checkstyleConfig }\n",
        "ext {\n  checkstyleConfig = file('config/checkstyleRules.xml')\n}\nallprojects {\n  checkstyle {\n    configFile = checkstyleConfig\n  }\n}\n",
        "def rules = 'config/checkstyleRules.xml'\ncheckstyle {\n  configFile = file(rules)\n}\n",
        &format!(
            "def rules = 'config/checkstyleRules.xml'\n{}checkstyle {{\n  configFile = file(rules)\n}}\n",
            "configFile = other\n".repeat(20_000)
        ),
    ] {
        let code = JAVA.replace("{}", "x++;");
        let run = lint(
            &java,
            &[
                ("build.gradle", build),
                ("config/checkstyleRules.xml", &rules),
                (MAIN, &code),
            ],
        );
        assert!(
            run.findings
                .iter()
                .any(|found| found.1 == "checkstyle/NeedBraces"),
            "{build}: {:?} {:?}",
            run.findings,
            run.warnings
        );
    }
}

#[test]
fn rules_of_one_task_are_not_used_for_every_file() {
    let Some(java) = java() else {
        return;
    };
    let set = "configFile = file('config/other.xml')";
    for build in [
        format!("task checkstyleExtra(type: Checkstyle) {{\n  {set}\n}}\n"),
        format!("tasks.withType(Checkstyle).configureEach {{\n  if (name == 'checkstyleTest') {{\n    {set}\n  }}\n}}\n"),
        format!("tasks.withType(Checkstyle) {{\n  if (it.name == 'checkstyleTest') it.{set}\n}}\n"),
        format!("tasks.withType(Checkstyle).matching {{ it.name == 'checkstyleTest' }}.configureEach {{\n  {set}\n}}\n"),
        format!("checkstyleTest.configure {{\n  {set}\n}}\n"),
        format!("tasks.checkstyleTest.configure {{\n  {set}\n}}\n"),
        format!("project.checkstyleTest {{\n  {set}\n}}\n"),
        format!("project.checkstyleTest.{set}\n"),
        format!("configure(checkstyleTest) {{\n  {set}\n}}\n"),
        format!("[checkstyleTest].each {{ it.{set} }}\n"),
        format!("rootProject.project(':a') {{\n  checkstyle {{\n    {set}\n  }}\n}}\n"),
        format!("configure([project(':a'), project(':b')]) {{\n  checkstyle {{\n    {set}\n  }}\n}}\n"),
        "val checkstyleTest by tasks.getting(Checkstyle::class) {\n  configFile = file(\"config/other.xml\")\n}\n".to_owned(),
        "tasks.\"checkstyleTest\"(Checkstyle::class) {\n  configFile = file(\"config/other.xml\")\n}\n".to_owned(),
    ] {
        let other = RULES.replace("EmptyBlock", "NeedBraces");
        let code = JAVA.replace("line", "row");
        let files = [("build.gradle", build.as_str()), ("config/other.xml", &other), (MAIN, &code)];
        let run = lint(&java, &files);
        assert!(
            run.findings.iter().any(|found| found.1 == "checkstyle/EmptyBlock"),
            "{build}: {:?}", run.findings
        );
        assert!(run.warnings.join("\n").contains("configFile"), "{build}: {:?}", run.warnings);
    }
}

#[test]
fn rules_in_a_variable_that_cannot_be_read_are_named() {
    let Some(java) = java() else {
        return;
    };
    let twice =
        "def rules = file('config/checkstyle/checkstyle.xml')\nif (a) { rules = new File(b) }\n";
    for (build, named) in [
        (
            "checkstyle {\n  configFile = someRules\n}\n".to_owned(),
            Some("someRules"),
        ),
        (
            "checkstyle {\n  configFile = file(rulesFor(1))\n}\n".to_owned(),
            Some("file(rulesFor(1))"),
        ),
        (
            "checkstyle { toolVersion = '1'; setConfigFile(someRules) }\n".to_owned(),
            Some("someRules"),
        ),
        (
            "checkstyle.configFile = someRules\n".to_owned(),
            Some("someRules"),
        ),
        (
            format!("{twice}checkstyle {{\n  configFile = rules\n}}\n"),
            Some("rules"),
        ),
        (
            "plugins.withId('checkstyle') { detekt { config = detektRules } }\n".to_owned(),
            None,
        ),
    ] {
        let run = lint(&java, &[("build.gradle", &build)]);
        let warnings = run.warnings.join("\n");
        let is_named = warnings.contains("names the Checkstyle rules");
        assert_eq!(is_named, named.is_some(), "{build} {warnings}");
        assert!(
            warnings.contains(named.unwrap_or_default()),
            "{build} {warnings}"
        );
    }
}

#[test]
fn settings_in_the_parent_of_the_root_pom_are_named() {
    let Some(java) = java() else {
        return;
    };
    let own = "<project><parent><groupId>demo</groupId><artifactId>root</artifactId><relativePath>parent/pom.xml</relativePath></parent><artifactId>app</artifactId></project>\n";
    let parent = pom(&format!(
        "<configuration>{LOCATION}<excludes>**/gen/**</excludes></configuration>"
    ));
    let run = lint(&java, &[("pom.xml", own), ("parent/pom.xml", &parent)]);
    let named = |line: &&String| {
        line.starts_with("warning: parent/pom.xml sets ")
            && line.ends_with(" for Checkstyle, which rasp does not follow")
    };
    let count = run.warnings.iter().filter(named).count();
    assert_eq!(count, 1, "{:?}", run.warnings);
}
