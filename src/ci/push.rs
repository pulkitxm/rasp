use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use anyhow::Result;

use crate::hooks::git;
use crate::hooks::run::{NO_REFS, PUSH_REMOTE};
use crate::pipeline::Loaded;
use crate::pipeline::config::DEFAULT_PIPELINE;
use crate::workspaces::Workspace;
use crate::workspaces::detect::Kind;

const RELEASE: &str = "release";
const MANIFESTS: &[&str] = &[
    "package.json",
    "project.json",
    "Cargo.toml",
    "go.mod",
    "pyproject.toml",
];
const FIRST_BYTE: Duration = Duration::from_millis(300);
const FIRST_BYTE_IN_A_HOOK: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Wanted {
    pub(super) target: &'static str,
    pub(super) base: Option<String>,
}

#[derive(Debug)]
struct Ref {
    local: String,
    remote: String,
    sha: String,
    remote_sha: String,
}

fn is_zero(sha: &str) -> bool {
    sha.bytes().all(|byte| byte == b'0')
}

fn parse(text: &str) -> Vec<Ref> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let (local, sha, remote, remote_sha) =
                (words.next()?, words.next()?, words.next()?, words.next()?);
            Some(Ref {
                local: local.to_owned(),
                remote: remote.to_owned(),
                sha: sha.to_owned(),
                remote_sha: remote_sha.to_owned(),
            })
        })
        .collect()
}

fn commit(top: &Path, revision: &str) -> Option<String> {
    let wanted = format!("{revision}^{{commit}}");
    git::text(top, &["rev-parse", "--verify", "-q", &wanted]).ok()
}

fn refs(top: &Path, input: &str) -> Vec<Ref> {
    let pushed = parse(input);
    if !pushed.is_empty() {
        return pushed;
    }
    let Some(head) = commit(top, "HEAD") else {
        return Vec::new();
    };
    vec![Ref {
        local: "HEAD".to_owned(),
        remote: String::new(),
        sha: head,
        remote_sha: upstream(top).unwrap_or_else(|| "0".to_owned()),
    }]
}

fn upstream(top: &Path) -> Option<String> {
    let name = git::text(top, &["rev-parse", "--symbolic-full-name", "@{upstream}"]).ok()?;
    name.starts_with("refs/remotes/")
        .then(|| commit(top, &name))
        .flatten()
}

fn place_of_the_remote() -> String {
    std::env::var(PUSH_REMOTE).map_or_else(
        |_| "refs/remotes/".to_owned(),
        |remote| format!("refs/remotes/{remote}/"),
    )
}

fn base(top: &Path, pushed: &Ref) -> Option<String> {
    if !is_zero(&pushed.remote_sha) && commit(top, &pushed.remote_sha).is_some() {
        let is_ancestor = [
            "merge-base",
            "--is-ancestor",
            &pushed.remote_sha,
            &pushed.sha,
        ];
        return git::text(top, &is_ancestor)
            .is_ok()
            .then(|| pushed.remote_sha.clone());
    }
    let place = place_of_the_remote();
    let there = format!("--glob={place}*");
    let new = ["rev-list", "--boundary", &pushed.sha, "--not", &there, "--"];
    let listed = git::text(top, &new).ok()?;
    let known: Vec<&str> = if listed.is_empty() {
        vec![&pushed.sha]
    } else {
        listed
            .lines()
            .filter_map(|line| line.strip_prefix('-'))
            .collect()
    };
    let [one] = known.as_slice() else {
        return None;
    };
    let tips = ["for-each-ref", "--format=%(objectname)", &place];
    let is_a_tip = git::text(top, &tips).ok()?.lines().any(|tip| tip == *one);
    let has_new_roots = || {
        let roots = [
            "rev-list",
            "--max-parents=0",
            &pushed.sha,
            "--not",
            &there,
            "--",
        ];
        git::text(top, &roots).is_ok_and(|roots| !roots.is_empty())
    };
    (is_a_tip && !has_new_roots()).then(|| (*one).to_owned())
}

fn is_dirty(top: &Path) -> bool {
    let status = [
        "status",
        "--porcelain",
        "--untracked-files=normal",
        "--ignore-submodules=none",
    ];
    git::text(top, &status).is_ok_and(|changes| !changes.is_empty())
}

fn changed(top: &Path, base: &str) -> Result<Vec<String>> {
    let differ = [
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--ignore-submodules=none",
        base,
        "--",
    ];
    let mut files = git::paths(top, &differ)?;
    files.extend(git::paths(
        top,
        &["ls-files", "-z", "--others", "--exclude-standard"],
    )?);
    Ok(files)
}

fn reaches_everything(top: &Path, root: &Path, base: &str) -> bool {
    let (Ok(workspace), Ok(files)) = (Workspace::load(root), changed(top, base)) else {
        return true;
    };
    if workspace.tools.contains(&"nx") || workspace.managers.contains(&Kind::Go) {
        return true;
    }
    let (top, home) = (git::real(top), git::real(&workspace.root));
    let packages: Vec<&str> = workspace
        .packages
        .iter()
        .map(|package| package.path.as_str())
        .filter(|path| *path != ".")
        .collect();
    let is_free = |file: &Path| {
        let is_manifest = file
            .file_name()
            .is_some_and(|name| MANIFESTS.iter().any(|manifest| name == *manifest));
        let is_in_a_package = file
            .strip_prefix(&home)
            .is_ok_and(|inside| packages.iter().any(|path| inside.starts_with(path)));
        !file.is_dir()
            && (file.extension().is_some_and(|ending| ending == "md")
                || is_in_a_package && !is_manifest)
    };
    !files.iter().all(|file| is_free(&top.join(file)))
}

fn has_a_tag(top: &Path) -> bool {
    git::text(top, &["tag", "--points-at", "HEAD"]).is_ok_and(|found| !found.trim().is_empty())
}

fn is_on_a_remote(top: &Path) -> bool {
    let there = format!("--glob={}*", place_of_the_remote());
    let missing = ["rev-list", "--max-count=1", "HEAD", "--not", &there];
    git::text(top, &missing).is_ok_and(|found| found.trim().is_empty())
}

pub(super) fn wanted(loaded: &Loaded) -> Result<Vec<Wanted>> {
    let mut out = std::io::stdout().lock();
    let Ok(top) = git::toplevel(&loaded.root) else {
        return Ok(vec![Wanted {
            target: DEFAULT_PIPELINE,
            base: None,
        }]);
    };
    let has_no_refs = std::env::var_os(NO_REFS).is_some();
    let may_push_a_tag = has_no_refs && has_a_tag(&top);
    if has_no_refs && !may_push_a_tag && is_on_a_remote(&top) {
        writeln!(
            out,
            "the hook got no list of what is pushed, and this commit is on a remote already, so there is nothing to run"
        )?;
        return Ok(Vec::new());
    }
    let patience = if std::env::var_os("RASP_HOOK").is_some() {
        FIRST_BYTE_IN_A_HOOK
    } else {
        FIRST_BYTE
    };
    let input = crate::hooks::run::piped(patience)?.data();
    let head = commit(&top, "HEAD");
    let mut refs = refs(&top, &String::from_utf8_lossy(&input));
    if let Some(sha) = head.clone().filter(|_| may_push_a_tag) {
        refs.push(Ref {
            local: "HEAD".to_owned(),
            remote: "refs/tags/".to_owned(),
            sha,
            remote_sha: "0".to_owned(),
        });
    }
    if refs.is_empty() {
        writeln!(out, "there is no commit to push yet")?;
        return Ok(Vec::new());
    }
    if refs.iter().all(|pushed| is_zero(&pushed.sha)) {
        writeln!(out, "this push only deletes, there is nothing to run")?;
        return Ok(Vec::new());
    }
    let has_release = loaded.config.pipelines.contains_key(RELEASE);
    let mut bases: BTreeSet<Option<String>> = BTreeSet::new();
    let mut releases = false;
    let mut runs_here = false;
    for pushed in refs.iter().filter(|pushed| !is_zero(&pushed.sha)) {
        if commit(&top, &pushed.sha) != head {
            writeln!(
                out,
                "{} is not checked out here, so its commits were not checked; check it out and run `rasp ci`",
                pushed.local
            )?;
            continue;
        }
        runs_here = true;
        if pushed.remote.starts_with("refs/tags/") {
            if has_release {
                releases = true;
            } else {
                _ = bases.insert(None);
            }
        } else {
            _ = bases.insert(base(&top, pushed));
        }
    }
    if runs_here && is_dirty(&top) {
        writeln!(
            out,
            "note: some files differ from the commit you push; rasp checks the files as they are now"
        )?;
    }
    let mut wanted = Vec::new();
    if !bases.is_empty() {
        let mut bases = bases.into_iter();
        let base = bases
            .next()
            .flatten()
            .filter(|base| bases.next().is_none() && !reaches_everything(&top, &loaded.root, base));
        wanted.push(Wanted {
            target: DEFAULT_PIPELINE,
            base,
        });
    }
    if releases {
        wanted.push(Wanted {
            target: RELEASE,
            base: None,
        });
    }
    Ok(wanted)
}
