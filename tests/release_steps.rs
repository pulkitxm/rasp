#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const GH: &str = r#"#!/usr/bin/env bash
set -euo pipefail
assets="$STATE/assets"
mkdir -p "$assets"
command="$1 $2"
shift 2
files=()
clobber=""
folder=.
patterns=()
filter=.
while [ $# -gt 0 ]; do
  case "$1" in
    --repo | --title | --json) shift ;;
    --clobber) clobber=1 ;;
    --generate-notes) ;;
    --dir) folder="$2"; shift ;;
    --pattern) patterns+=("$2"); shift ;;
    --pattern=*) patterns+=("${1#*=}") ;;
    --jq) filter="$2"; shift ;;
    v*) ;;
    *) files+=("$1") ;;
  esac
  shift
done
echo "$command ${files[*]##*/}" >> "$STATE/calls"
case "$command" in
  "release view")
    if [ ! -e "$STATE/draft" ]; then echo "release not found" >&2; exit 1; fi
    ls "$assets" | jq -Rn --argjson draft "$(cat "$STATE/draft")" \
      '{isDraft: $draft, assets: [inputs | {name: .}]}' | jq -r "$filter"
    ;;
  "release create")
    if [ "$(cat "$STATE/draft" 2>/dev/null)" = false ]; then echo "already exists" >&2; exit 1; fi
    if [ -e "$STATE/refuse" ]; then echo "upload refused, and the draft stays" >&2; echo true > "$STATE/draft"; exit 1; fi
    cp "${files[@]}" "$assets"
    echo false > "$STATE/draft"
    ;;
  "release upload")
    for file in "${files[@]}"; do
      if [ -z "$clobber" ] && [ -e "$assets/${file##*/}" ]; then echo "asset under the same name already exists" >&2; exit 1; fi
    done
    for file in "${files[@]}"; do
      if [ "${file##*/}" = "$(cat "$STATE/broken" 2>/dev/null)" ]; then echo "upload refused" >&2; exit 1; fi
      cp "$file" "$assets"
    done
    ;;
  "release download")
    if [ -e "$STATE/outage" ]; then echo "the connection was lost" >&2; exit 1; fi
    mkdir -p "$folder"
    for pattern in "${patterns[@]}"; do cp "$assets"/$pattern "$folder"; done
    ;;
  "api repos/owner/rasp/releases?per_page=20") jq -r "$filter" "$STATE/releases" ;;
  "api repos/owner/rasp/releases/latest") jq -r ".[0] | $filter" "$STATE/releases" ;;
  "api repos/owner/rasp/releases/tags/v9.9.9")
    if [ -e "$STATE/no-api" ]; then echo "HTTP 502" >&2; exit 1; fi
    ls "$assets" | jq -Rn '{assets: [inputs | {name: ., state: "uploaded"}]}' | jq -r "$filter"
    ;;
esac
"#;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn program(path: &Path, text: &str) {
    write(path, text);
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn workflow(name: &str) -> serde_yaml_ng::Value {
    serde_yaml_ng::from_str(&read(&root().join(".github/workflows").join(name))).unwrap()
}

fn step(file: &str, job: &str, name: &str) -> String {
    let workflow = workflow(file);
    let step = workflow["jobs"][job]["steps"]
        .as_sequence()
        .unwrap()
        .iter()
        .find(|step| step["name"] == name)
        .unwrap();
    assert!(step.get("shell").is_none(), "run it with that shell here");
    step["run"].as_str().unwrap().to_owned()
}

struct Release {
    dir: tempfile::TempDir,
}

impl Release {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        program(&dir.path().join("bin/gh"), GH);
        std::fs::create_dir_all(dir.path().join("temp")).unwrap();
        Self { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn run(&self, script: &str) -> Output {
        let old = self.path("temp/old");
        if old.exists() {
            std::fs::remove_dir_all(old).unwrap();
        }
        Command::new("bash")
            .args(["-e", "-c", script])
            .current_dir(self.dir.path())
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    self.path("bin").display(),
                    std::env::var("PATH").unwrap()
                ),
            )
            .env("STATE", self.dir.path())
            .env("RUNNER_TEMP", self.path("temp"))
            .env("TAG", "v9.9.9")
            .env("GITHUB_REPOSITORY", "owner/rasp")
            .env("GITHUB_STEP_SUMMARY", self.path("summary"))
            .output()
            .unwrap()
    }

    fn sums_are_right(&self) {
        let output = Command::new("sha256sum")
            .args(["--check", "--strict", "SHA256SUMS"])
            .current_dir(self.path("assets"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }
}

fn create() -> String {
    step("release.yml", "release", "Create release")
}

fn archives(release: &Release, text: &str) {
    write(&release.path("release/rasp-a.tar.xz"), text);
    let sums = Command::new("sh")
        .args(["-c", "cd release && sha256sum rasp-* > SHA256SUMS"])
        .current_dir(release.dir.path())
        .status()
        .unwrap();
    assert!(sums.success());
}

#[test]
fn a_release_that_stays_a_draft_fails_the_step() {
    let release = Release::new();
    archives(&release, "one");
    write(&release.path("refuse"), "");
    let output = release.run(&create());
    assert!(!output.status.success(), "{output:?}");
    std::fs::remove_file(release.path("refuse")).unwrap();
    let output = release.run(&create());
    assert!(output.status.success(), "{output:?}");
    assert_eq!(read(&release.path("draft")), "false\n");
    release.sums_are_right();
}

#[test]
fn a_second_run_keeps_the_archives_that_are_published() {
    let release = Release::new();
    archives(&release, "one");
    assert!(release.run(&create()).status.success());
    archives(&release, "two");
    let output = release.run(&create());
    assert!(output.status.success(), "{output:?}");
    assert_eq!(read(&release.path("assets/rasp-a.tar.xz")), "one");
    assert!(read(&release.path("summary")).contains("left as they are"));
    release.sums_are_right();
}

#[test]
fn a_published_release_without_checksums_gets_its_archives() {
    let release = Release::new();
    archives(&release, "one");
    write(&release.path("draft"), "false\n");
    let output = release.run(&create());
    assert!(output.status.success(), "{output:?}");
    release.sums_are_right();
}

#[test]
fn the_checksums_follow_packages_that_are_built_again() {
    let release = Release::new();
    archives(&release, "one");
    assert!(release.run(&create()).status.success());
    let upload = step("release.yml", "packages", "Upload to the release");
    for text in ["first", "second"] {
        drop(std::fs::remove_dir_all(release.path("dist")));
        write(&release.path("dist/rasp.deb"), text);
        write(&release.path("dist/rasp.rb"), "same");
        let output = release.run(&upload);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(read(&release.path("assets/rasp.deb")), text);
        assert_eq!(read(&release.path("assets/SHA256SUMS")).lines().count(), 3);
        release.sums_are_right();
    }
}

#[test]
fn checksums_name_no_package_that_was_not_uploaded() {
    let release = Release::new();
    archives(&release, "one");
    assert!(release.run(&create()).status.success());
    let upload = step("release.yml", "packages", "Upload to the release");
    write(&release.path("dist/rasp.deb"), "first");
    write(&release.path("broken"), "rasp.deb");
    let output = release.run(&upload);
    assert!(!output.status.success(), "{output:?}");
    release.sums_are_right();
}

#[test]
fn signed_packages_that_were_attached_in_part_are_attached_again() {
    let release = Release::new();
    let attach = step(
        "site.yml",
        "repositories",
        "Attach the signed packages to the release",
    );
    write(&release.path("packages/rasp_9.9.9-1_amd64.deb"), "one");
    write(&release.path("packages/rasp_9.9.9-1_arm64.deb"), "one");
    write(&release.path("broken"), "rasp_9.9.9-1_arm64.deb");
    assert!(!release.run(&attach).status.success());
    std::fs::remove_file(release.path("broken")).unwrap();
    write(&release.path("packages/rasp_9.9.9-1_amd64.deb"), "two");
    let output = release.run(&attach);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(read(&release.path("assets/rasp_9.9.9-1_amd64.deb")), "two");
    assert_eq!(read(&release.path("assets/rasp_9.9.9-1_arm64.deb")), "one");
}

#[test]
fn published_packages_are_never_built_again_because_a_download_failed() {
    let reuse = format!(
        "export VERSION=9.9.9 GITHUB_OUTPUT=\"$STATE/output\"\n{}",
        step(
            "site.yml",
            "repositories",
            "Reuse the signed packages of the release",
        )
    );
    let names = [
        "rasp_9.9.9-1_amd64.deb",
        "rasp_9.9.9-1_arm64.deb",
        "rasp-9.9.9-1.x86_64.rpm",
        "rasp-9.9.9-1.aarch64.rpm",
        "rasp-9.9.9-r1.x86_64.apk",
        "rasp-9.9.9-r1.aarch64.apk",
    ];
    for (attached, trouble, outcome) in [
        (0, "", Some("found=false\n")),
        (5, "", Some("found=false\n")),
        (6, "", Some("found=true\n")),
        (6, "outage", None),
        (6, "no-api", None),
    ] {
        let release = Release::new();
        program(&release.path("bin/sleep"), "#!/bin/sh\n");
        for name in &names[..attached] {
            write(&release.path("assets").join(name), name);
        }
        if !trouble.is_empty() {
            write(&release.path(trouble), "");
        }
        let output = release.run(&reuse);
        let why = format!("{attached} {trouble}: {output:?}");
        assert_eq!(output.status.success(), outcome.is_some(), "{why}");
        assert_eq!(
            read(&release.path("output")),
            outcome.unwrap_or_default(),
            "{why}"
        );
        let downloaded = release.path("packages").join(names[5]);
        assert_eq!(downloaded.exists(), outcome == Some("found=true\n"));
    }
}

#[test]
fn a_release_without_packages_fails_the_site_that_follows_it() {
    let steps = &workflow("site.yml")["jobs"]["repositories"]["steps"];
    let find = steps
        .as_sequence()
        .unwrap()
        .iter()
        .find(|step| step["id"] == "release")
        .unwrap();
    let complete = find["env"]["COMPLETE"].as_str().unwrap();
    let old = r#"{"tag_name": "v9.9.8", "assets": [{"name": "SHA256SUMS"}, {"name": "rasp-x86_64.pkg.tar.zst"}]}"#;
    for (event, assets, passes, tag) in [
        ("workflow_run", "[]", false, None),
        ("push", "[]", true, Some("v9.9.8")),
        (
            "workflow_run",
            r#"[{"name": "SHA256SUMS"}, {"name": "rasp-x86_64.pkg.tar.zst"}]"#,
            true,
            Some("v9.9.9"),
        ),
    ] {
        let release = Release::new();
        write(
            &release.path("releases"),
            &format!(r#"[{{"tag_name": "v9.9.9", "assets": {assets}}}, {old}]"#),
        );
        let output = release.run(&format!(
            "export COMPLETE='{complete}' GITHUB_EVENT_NAME={event} GITHUB_OUTPUT=\"$STATE/output\"\n{}",
            find["run"].as_str().unwrap()
        ));
        let said = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.success(), passes, "{event}: {output:?}");
        assert_eq!(said.contains("stay at v9.9.8"), assets == "[]", "{said}");
        assert_eq!(
            read(&release.path("output")).lines().next(),
            tag.map(|tag| format!("tag={tag}")).as_deref()
        );
    }
}

#[test]
fn a_deploy_waits_for_the_packages_of_the_latest_release() {
    const SITE: &str = r#"#!/usr/bin/env bash
set -euo pipefail
case "$1 $2" in
  "run list") echo "7 completed success" ;;
  "run download") while [ "$1" != --dir ]; do shift; done; cp "$STATE/artifact.tar" "$2" ;;
  "release view") echo v9.9.9 ;;
esac
"#;
    for (carried, passes) in [("9.9.9", true), ("9.9.8", false)] {
        let release = Release::new();
        program(&release.path("bin/gh"), SITE);
        write(&release.path("new/docs/index.html"), "docs");
        write(
            &release.path("new/apt/dists/stable/main/binary-amd64/Packages"),
            &format!("Package: rasp\nVersion: {carried}-1\nArchitecture: amd64\n"),
        );
        let script = release.path("copy/scripts/site-from-ci.sh");
        program(&script, &read(&root().join("scripts/site-from-ci.sh")));
        let output = release.run(
            "tar -cf artifact.tar -C new .
git init -q copy
git -C copy -c user.name=a -c user.email=a@b.c -c commit.gpgsign=false commit -q --allow-empty -m a
copy/scripts/site-from-ci.sh",
        );
        assert_eq!(output.status.success(), passes, "{carried}: {output:?}");
        let said = String::from_utf8_lossy(&output.stderr);
        assert_eq!(said.contains("latest release is v9.9.9"), !passes, "{said}");
    }
}

const ARCHIVES: &str = r#"mkdir one assets
echo rasp | tee one/rasp > one/rasp.exe
echo MIT > one/LICENSE
echo notices > one/THIRD-PARTY-LICENSES.txt
for target in aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-musl x86_64-unknown-linux-musl; do
  tar -cJf "assets/rasp-$target.tar.xz" -C one rasp LICENSE THIRD-PARTY-LICENSES.txt
done
(cd one && zip -q ../assets/rasp-x86_64-pc-windows-msvc.zip rasp.exe)
cd assets
cp rasp-x86_64-pc-windows-msvc.zip rasp-chocolatey.zip
sha256sum rasp-*-* > SHA256SUMS"#;

#[test]
fn sources_that_are_built_again_later_are_the_same() {
    if !Path::new("/usr/bin/dpkg-buildpackage").exists() {
        return;
    }
    let release = Release::new();
    let built = release.run(ARCHIVES);
    assert!(built.status.success(), "{built:?}");
    for name in [
        "build-ppa-sources.sh",
        "fetch-binaries.sh",
        "check-package-licenses.py",
    ] {
        program(
            &release.path("copy/scripts").join(name),
            &read(&root().join("scripts").join(name)),
        );
    }
    let sources = |revision: &str, notices: &str| {
        write(&release.path("copy/LICENSE"), notices);
        write(&release.path("copy/THIRD-PARTY-LICENSES.txt"), notices);
        let output = release.run(&format!(
            "copy/scripts/build-ppa-sources.sh v9.9.9 {revision} {revision}"
        ));
        assert!(output.status.success(), "{output:?}");
        std::fs::read(release.path(revision).join("rasp_9.9.9.orig.tar.xz")).unwrap()
    };
    assert!(sources("1", "then") == sources("2", "now"));
}

#[test]
fn an_archive_that_the_checksums_do_not_name_is_never_used() {
    let release = Release::new();
    let fetch = format!(
        "{} v9.9.9 out",
        root().join("scripts/fetch-binaries.sh").display()
    );
    let built = release.run(ARCHIVES);
    assert!(built.status.success(), "{built:?}");
    let output = release.run(&fetch);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        read(&release.path("out/x86_64-pc-windows-msvc/rasp.exe")),
        "rasp\n"
    );
    let sums = read(&release.path("assets/SHA256SUMS"));
    let (line, rest) = sums.split_once('\n').unwrap();
    let (_, names) = line.split_once(' ').unwrap();
    for (sums, trouble) in [
        (
            rest.to_owned(),
            "does not name rasp-aarch64-apple-darwin.tar.xz",
        ),
        (
            format!("{} {names}\n{rest}", "0".repeat(64)),
            "did NOT match",
        ),
    ] {
        write(&release.path("assets/SHA256SUMS"), &sums);
        let output = release.run(&fetch);
        assert!(!output.status.success(), "{output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(trouble),
            "{output:?}"
        );
    }
    write(&release.path("assets/SHA256SUMS"), &sums);
    std::fs::remove_file(release.path("assets/rasp-aarch64-unknown-linux-musl.tar.xz")).unwrap();
    std::fs::remove_dir_all(release.path("out")).unwrap();
    assert!(!release.run(&fetch).status.success());
}

#[test]
fn a_refused_upload_to_pypi_fails_its_job() {
    let workflow = workflow("release.yml");
    let upload = workflow["jobs"]["pypi"]["steps"]
        .as_sequence()
        .unwrap()
        .iter()
        .find(|step| {
            step["uses"]
                .as_str()
                .is_some_and(|uses| uses.starts_with("pypa/gh-action-pypi-publish@"))
        })
        .unwrap();
    assert!(upload.get("continue-on-error").is_none(), "{upload:?}");
}

#[test]
fn the_images_are_reported_after_they_ran() {
    let workflow = workflow("release.yml");
    let steps = workflow["jobs"]["image"]["steps"].as_sequence().unwrap();
    let push = steps
        .iter()
        .position(|step| step["with"]["push"] == true)
        .unwrap();
    let says = |step: &serde_yaml_ng::Value| {
        step["run"]
            .as_str()
            .is_some_and(|run| run.contains("Docker: "))
    };
    assert!(!steps[..push].iter().any(says));
    assert!(steps[push..].iter().any(says));
}

const SECRETS: [&str; 9] = [
    "TOKEN",
    "OIDC_TOKEN",
    "NODE_AUTH_TOKEN",
    "GH_TOKEN",
    "AUR_SSH_PRIVATE_KEY",
    "SNAPCRAFT_STORE_CREDENTIALS",
    "LAUNCHPAD_SIGNING_KEY",
    "OVSX_PAT",
    "TAGS",
];

#[test]
fn a_channel_without_its_secret_fails_its_job() {
    for (file, job, name) in [
        ("release.yml", "crates", "Publish"),
        ("release.yml", "npm", "Publish packages"),
        (
            "release.yml",
            "image",
            "Check that Docker Hub has the image",
        ),
        ("release.yml", "winget", "Open the WinGet pull request"),
        ("release.yml", "aur", "Push rasp-bin"),
        ("snap.yml", "snap", "Upload the snap"),
        ("ppa.yml", "ppa", "Sign and upload to the PPA"),
        (
            "release-follow-up.yml",
            "manifests",
            "Say that the app cannot write",
        ),
        (
            "release-follow-up.yml",
            "pin",
            "Say that the app cannot write",
        ),
        ("vscode-publish.yml", "publish", "Open VSX"),
    ] {
        let release = Release::new();
        let output = release.run(&format!(
            "export {}\n{}",
            SECRETS.map(|name| format!("{name}=")).join(" "),
            step(file, job, name)
        ));
        let said = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(1), "{file} {job}: {output:?}");
        assert!(said.contains("::error::"), "{file} {job}: {output:?}");
    }
}

#[test]
fn the_extension_is_published_when_another_channel_failed() {
    let job = &workflow("vscode-publish.yml")["jobs"]["publish"];
    assert!(job.get("if").is_none(), "{job:?}");
    let check = step(
        "vscode-publish.yml",
        "publish",
        "Check that the release is published",
    );
    for (draft, passes) in [(None, false), (Some("true"), false), (Some("false"), true)] {
        let release = Release::new();
        if let Some(draft) = draft {
            write(&release.path("draft"), draft);
        }
        let output = release.run(&check);
        assert_eq!(output.status.success(), passes, "{draft:?}: {output:?}");
    }
}

#[test]
fn a_snap_that_the_store_does_not_serve_fails_its_job() {
    const CURL: &str = r#"#!/bin/sh
echo asked >> "$STATE/calls"
if [ "$(wc -l < "$STATE/calls")" -lt 3 ]; then exit 22; fi
echo '{"channel-map": [
  {"channel": {"architecture": "amd64", "name": "stable"}, "version": "9.9.9"},
  {"channel": {"architecture": "arm64", "name": "stable"}, "version": "9.9.8"},
  {"channel": {"architecture": "arm64", "name": "edge"}, "version": "9.9.9"}]}'
"#;
    let check = step("snap.yml", "snap", "Check that the store serves it");
    for (platform, asked) in [("amd64", 3), ("arm64", 20), ("s390x", 20)] {
        let release = Release::new();
        program(&release.path("bin/curl"), CURL);
        program(&release.path("bin/sleep"), "#!/bin/sh\n");
        let output = release.run(&format!("PLATFORM={platform}\n{check}"));
        assert_eq!(output.status.success(), platform == "amd64", "{output:?}");
        assert_eq!(read(&release.path("calls")).lines().count(), asked);
    }
}

fn jobs(file: &str) -> Vec<(String, serde_yaml_ng::Value)> {
    workflow(file)["jobs"]
        .as_mapping()
        .unwrap()
        .iter()
        .map(|(name, job)| (name.as_str().unwrap().to_owned(), job.clone()))
        .collect()
}

fn called(job: &serde_yaml_ng::Value) -> Option<&str> {
    job["uses"].as_str()?.strip_prefix("./.github/workflows/")
}

fn waits_for_launchpad(file: &str) -> bool {
    jobs(file).iter().any(|(_, job)| {
        called(job).is_some_and(waits_for_launchpad)
            || job["steps"].as_sequence().is_some_and(|steps| {
                steps.iter().any(|step| {
                    step["run"]
                        .as_str()
                        .is_some_and(|run| run.contains("check-ppa.py"))
                })
            })
    })
}

#[test]
fn a_release_ends_without_waiting_for_launchpad() {
    assert!(!waits_for_launchpad("release.yml"));
    assert!(waits_for_launchpad("ppa-check.yml"));
}

#[test]
fn an_upload_to_launchpad_starts_the_check_of_its_builds() {
    const LAUNCHPAD_GH: &str = "#!/bin/sh\nif [ -e \"$STATE/refuse\" ]; then exit 1; fi\necho \"$*\" >> \"$STATE/calls\"\n";
    let (_, job) = jobs("ppa.yml")
        .into_iter()
        .find(|(_, job)| job["needs"] == "ppa")
        .unwrap();
    assert!(job.get("if").is_none(), "{job:?}");
    assert!(job.get("continue-on-error").is_none(), "{job:?}");
    let start = step("ppa.yml", "check", "Start the Launchpad check");
    for refused in [false, true] {
        let release = Release::new();
        program(&release.path("bin/gh"), LAUNCHPAD_GH);
        if refused {
            write(&release.path("refuse"), "");
        }
        let output = release.run(&format!(
            "export GITHUB_RUN_ID=77 GITHUB_SERVER_URL=https://github.com\n{start}"
        ));
        assert_eq!(output.status.success(), !refused, "{output:?}");
        assert_eq!(read(&release.path("summary")).is_empty(), refused);
        if !refused {
            assert_eq!(
                read(&release.path("calls")),
                "workflow run ppa-check.yml --repo owner/rasp --ref main -f run=77\n"
            );
        }
    }
    let inputs = &workflow("ppa-check.yml")["on"]["workflow_dispatch"]["inputs"];
    let names: Vec<_> = inputs.as_mapping().unwrap().keys().collect();
    assert_eq!(names, ["run"]);
}

#[test]
fn the_check_of_launchpad_fails_when_a_package_is_not_built() {
    let check = step(
        "ppa-check.yml",
        "builds",
        "Wait for the builds on Launchpad",
    );
    for (download, check_ppa, passes) in [(0, 0, true), (1, 0, false), (0, 1, false)] {
        let release = Release::new();
        program(
            &release.path("bin/gh"),
            &format!("#!/bin/sh\necho \"$*\" >> \"$STATE/calls\"\nexit {download}\n"),
        );
        write(
            &release.path("scripts/check-ppa.py"),
            &format!("import sys\nsys.exit({check_ppa} if sys.argv[1:] == ['ppa'] else 2)\n"),
        );
        let output = release.run(&format!("export RUN=77\n{check}"));
        assert_eq!(output.status.success(), passes, "{output:?}");
        assert_eq!(
            read(&release.path("calls")),
            "run download 77 --repo owner/rasp --name ppa --dir ppa\n"
        );
    }
}

fn granted(permissions: &serde_yaml_ng::Value, scope: &str) -> u8 {
    match permissions.as_str().or_else(|| permissions[scope].as_str()) {
        Some("write" | "write-all") => 2,
        Some("read" | "read-all") => 1,
        _ => 0,
    }
}

#[test]
fn a_called_workflow_asks_for_no_more_than_its_caller_grants() {
    let folder = root().join(".github/workflows");
    let mut calls = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let caller = entry.unwrap().file_name().into_string().unwrap();
        let rights = workflow(&caller)["permissions"].clone();
        for (name, job) in jobs(&caller) {
            let Some(file) = called(&job) else {
                continue;
            };
            calls += 1;
            let given = job.get("permissions").unwrap_or(&rights);
            let inner = workflow(file)["permissions"].clone();
            for (asks, job) in jobs(file) {
                let Some(wanted) = job
                    .get("permissions")
                    .unwrap_or(&inner)
                    .as_mapping()
                    .cloned()
                else {
                    continue;
                };
                for scope in wanted.keys().map(|scope| scope.as_str().unwrap()) {
                    assert!(
                        granted(&wanted.clone().into(), scope) <= granted(given, scope),
                        "{caller} {name} does not grant {scope} to {asks} of {file}"
                    );
                }
            }
        }
    }
    assert!(calls > 5, "{calls}");
}

#[test]
fn the_site_is_built_without_a_published_doctor_index_only_when_asked() {
    let site = workflow("site.yml");
    let input = &site["on"]["workflow_dispatch"]["inputs"]["allow_missing_doctor_index"];
    assert_eq!(input["type"], "boolean");
    assert_eq!(input["default"], false);
    let name = "Check that every published doctor pack is unchanged";
    let check = site["jobs"]["build"]["steps"]
        .as_sequence()
        .unwrap()
        .iter()
        .find(|step| step["name"] == name)
        .unwrap();
    assert_eq!(
        check["env"]["ALLOW_MISSING"],
        "${{ inputs.allow_missing_doctor_index }}"
    );
    for (allow, flag) in [("", ""), ("false", ""), ("true", "--allow-missing ")] {
        let release = Release::new();
        program(
            &release.path("bin/node"),
            "#!/bin/sh\necho \"$*\" >> \"$STATE/calls\"\n",
        );
        let output = release.run(&format!(
            "export ALLOW_MISSING={allow}\n{}",
            check["run"].as_str().unwrap()
        ));
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            read(&release.path("calls")),
            format!(
                "scripts/doctor.mjs check-published {flag}dist/doctor/v1 https://rasp.pulkit.page/doctor/v1/index.json\n"
            )
        );
    }
}

#[test]
fn an_image_on_docker_hub_passes_its_check() {
    let release = Release::new();
    let check = step(
        "release.yml",
        "image",
        "Check that Docker Hub has the image",
    );
    let output = release.run(&format!("TAGS=ghcr.io/a:1,docker.io/a:1\n{check}"));
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn the_repositories_of_the_site_are_never_skipped() {
    let workflow = workflow("published.yml");
    let routes = workflow["jobs"]["linux"]["strategy"]["matrix"]["include"]
        .as_sequence()
        .unwrap();
    for route in routes {
        let probe = route["probe"].as_str().unwrap_or_default();
        assert!(!probe.contains("rasp.pulkit.page"), "{route:?}");
    }
}

#[test]
fn a_registry_without_the_version_fails_the_install_check() {
    let release = Release::new();
    program(
        &release.path("bin/curl"),
        "#!/bin/sh\ncase \"$*\" in\n  *ghcr.io/token*) echo '{\"token\": \"t\"}' ;;\n  *-w*) printf 404 ;;\nesac\n",
    );
    let output = release.run(&format!(
        "{} 9.9.9 --quick",
        root().join("scripts/verify-install.sh").display()
    ));
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    for channel in ["ghcr", "dockerhub", "npm", "pypi", "crates.io"] {
        let row = text.lines().find(|line| line.starts_with(channel)).unwrap();
        assert_eq!(row.split_whitespace().nth(1), Some("FAIL"), "{row}");
    }
}

const PUKBOT: &str = r#"#!/usr/bin/env bash
set -euo pipefail
command="$1 $2"
echo "$command" >> "$STATE/pukbot"
if [ "$command" = "$(cat "$STATE/refuse-pukbot" 2>/dev/null)" ]; then echo "refused" >&2; exit 1; fi
case "$command" in
  "commit create")
    while [ "$1" != --branch ]; do shift; done
    git commit -q -m new
    git push -q "$STATE/fork.git" "HEAD:refs/heads/$2"
    ;;
  "ref create") git push -q "$STATE/fork.git" "HEAD:$3" ;;
esac
"#;
const WINGET_GH: &str = r#"#!/usr/bin/env bash
set -euo pipefail
case "$1 $2" in
  "release download") while [ "$1" != --dir ]; do shift; done; cp "$STATE"/winget/* "$2" ;;
  "pr list") cat "$STATE/pending" 2>/dev/null || true ;;
esac
"#;

fn winget() -> Release {
    let release = Release::new();
    program(&release.path("bin/gh"), WINGET_GH);
    program(&release.path("bin/pukbot"), PUKBOT);
    let setup = r#"
git config --global init.defaultBranch master
git config --global user.name a
git config --global user.email a@b.c
git config --global uploadpack.allowFilter true
git config --global uploadpack.allowAnySHA1InWant true
git config --global "url.file://$STATE/upstream.git.insteadOf" https://github.com/microsoft/winget-pkgs.git
git config --global "url.file://$STATE/fork.git.insteadOf" https://github.com/pulkitxm/winget-pkgs.git
git init -q work
cd work
mkdir -p manifests/p/Other/App/1
echo x > manifests/p/Other/App/1/a.yaml
git add .
git commit -qm first
git clone -q --bare . "$STATE/upstream.git"
git switch -qc pulkitxm-rasp-9.9.8
mkdir -p manifests/p/Pulkitxm/Rasp/9.9.8
echo old > manifests/p/Pulkitxm/Rasp/9.9.8/Pulkitxm.Rasp.yaml
git add .
git commit -qm old
git clone -q --bare . "$STATE/fork.git"
mkdir "$STATE/new" "$STATE/winget"
cd "$STATE/new"
for name in Pulkitxm.Rasp.installer Pulkitxm.Rasp.locale.en-US Pulkitxm.Rasp; do
  echo 'PackageVersion: "9.9.9"' > "$name.yaml"
done
zip -q "$STATE/winget/rasp-winget-manifests.zip" ./*.yaml
cd "$STATE/winget"
sha256sum rasp-winget-manifests.zip > SHA256SUMS
"#;
    let output = release.run(&format!("export HOME=\"$STATE/home\"\nmkdir home\n{setup}"));
    assert!(output.status.success(), "{output:?}");
    release
}

fn submit(release: &Release) -> Output {
    release.run(&format!(
        "export HOME=\"$STATE/home\"\n{} v9.9.9",
        root().join("scripts/submit-winget.sh").display()
    ))
}

fn in_fork(release: &Release, branch: &str) -> String {
    let output = release.run(&format!(
        "git -C fork.git ls-tree -r --name-only {branch} manifests/p/Pulkitxm"
    ));
    String::from_utf8(output.stdout).unwrap()
}

const FILES: &str = "manifests/p/Pulkitxm/Rasp/9.9.9/Pulkitxm.Rasp.installer.yaml
manifests/p/Pulkitxm/Rasp/9.9.9/Pulkitxm.Rasp.locale.en-US.yaml
manifests/p/Pulkitxm/Rasp/9.9.9/Pulkitxm.Rasp.yaml
";

#[test]
fn an_open_winget_pull_request_moves_after_a_failure_half_way() {
    let release = winget();
    write(&release.path("pending"), "7 pulkitxm-rasp-9.9.8 9.9.8\n");
    write(&release.path("refuse-pukbot"), "pr edit");
    assert!(!submit(&release).status.success());
    assert_eq!(in_fork(&release, "pulkitxm-rasp-9.9.8"), FILES);
    std::fs::remove_file(release.path("refuse-pukbot")).unwrap();
    let output = submit(&release);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(in_fork(&release, "pulkitxm-rasp-9.9.8"), FILES);
    assert_eq!(
        read(&release.path("pukbot")),
        "commit create\npr edit\npr edit\n"
    );
}

#[test]
fn a_new_winget_pull_request_is_opened_after_a_failure_half_way() {
    let release = winget();
    write(&release.path("refuse-pukbot"), "pr create");
    assert!(!submit(&release).status.success());
    std::fs::remove_file(release.path("refuse-pukbot")).unwrap();
    let output = submit(&release);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(in_fork(&release, "pulkitxm-rasp-9.9.9"), FILES);
    assert_eq!(
        read(&release.path("pukbot")),
        "ref create\ncommit create\npr create\npr create\n"
    );
}

#[test]
fn the_packages_of_a_release_are_built_with_the_signing_keys() {
    let build = step("release.yml", "packages", "Build packages and manifests");
    for (gpg, apk, signed) in [
        ("gpg key", "apk key", "gpg key\napk key\n"),
        ("", "apk key", ""),
        ("gpg key", "", ""),
    ] {
        let release = Release::new();
        program(
            &release.path("scripts/package.sh"),
            "#!/bin/sh\ncat \"$RASP_GPG_KEY_FILE\" \"$RASP_APK_KEY_FILE\" > \"$STATE/keys\"\n",
        );
        let output = release.run(&format!(
            "export PACKAGES_GPG_KEY='{gpg}' APK_RSA_KEY='{apk}'\n{build}"
        ));
        assert_eq!(output.status.success(), !signed.is_empty(), "{output:?}");
        assert_eq!(read(&release.path("keys")), signed);
    }
}

#[test]
fn the_rpm_owns_the_folder_that_only_rasp_has() {
    let config = std::fs::read_to_string(root().join("packaging/nfpm.yaml")).unwrap();
    let config: serde_json::Value = serde_yaml_ng::from_str(&config).unwrap();
    let folders: Vec<_> = config["contents"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["type"] == "dir")
        .filter(|entry| entry["packager"].is_null() || entry["packager"] == "rpm")
        .map(|entry| entry["dst"].as_str().unwrap())
        .collect();
    assert_eq!(folders, ["/usr/share/licenses/rasp"]);
}

fn browsers_installed_after(plan: &[&str]) -> (bool, Vec<String>, String) {
    const NODE: &str = "#!/bin/sh\necho \"$2 $3\" >> \"$STATE/calls\"\ncase \"$(sed -n \"$(wc -l < \"$STATE/calls\")p\" \"$STATE/plan\")\" in\n  hangs) sleep 60 ;;\n  fails) exit 1 ;;\nesac\n";
    let release = Release::new();
    program(&release.path("bin/node"), NODE);
    program(&release.path("bin/sudo"), "#!/bin/sh\nexec \"$@\"\n");
    program(&release.path("bin/dpkg"), "#!/bin/sh\nexit 1\n");
    write(&release.path("plan"), &plan.join("\n"));
    let mirrors = release.path("mirrors");
    write(
        &mirrors,
        "http://azure.archive.ubuntu.com/ubuntu/\tpriority:1\nhttps://archive.ubuntu.com/ubuntu/\tpriority:2\n",
    );
    let output = release.run(&format!(
        "APT_MIRRORS={} PACKAGES_LIMIT=5 BROWSERS_LIMIT=5 {} webkit",
        mirrors.display(),
        root().join("site/scripts/install-browsers.sh").display()
    ));
    (
        output.status.success(),
        read(&release.path("calls"))
            .lines()
            .map(str::to_owned)
            .collect(),
        read(&mirrors),
    )
}

#[test]
fn browsers_that_install_at_once_are_installed_once() {
    let (is_installed, calls, mirrors) = browsers_installed_after(&["works", "works"]);
    assert!(is_installed);
    assert_eq!(calls, ["install-deps webkit", "install webkit"]);
    assert_eq!(mirrors.lines().count(), 2, "{mirrors}");
}

#[test]
fn a_browser_install_that_hangs_is_tried_again_from_another_mirror() {
    for (plan, wanted) in [
        (&["hangs", "works", "works"][..], 3),
        (&["works", "hangs", "works", "works"], 4),
        (&["fails", "hangs", "works", "works"], 4),
    ] {
        let (is_installed, calls, mirrors) = browsers_installed_after(plan);
        assert!(is_installed, "{plan:?}: {calls:?}");
        assert_eq!(calls.len(), wanted, "{plan:?}: {calls:?}");
        assert_eq!(mirrors, "https://archive.ubuntu.com/ubuntu/\tpriority:2\n");
    }
}

#[test]
fn a_browser_install_that_never_works_fails_after_three_tries() {
    let (is_installed, calls, mirrors) = browsers_installed_after(&["fails"; 9]);
    assert!(!is_installed);
    assert_eq!(calls, ["install-deps webkit"; 3]);
    assert_ne!(mirrors, "");
}
