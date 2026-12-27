use std::path::Path;

use crate::cop::{Cop, CopDef, Cx};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(ScriptPermission),
    ..CopDef::new("Lint/ScriptPermission")
};

struct ScriptPermission;

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use rustix::process::{getegid, geteuid, getgid, getgroups};
    use std::os::unix::fs::MetadataExt;

    let Ok(file) = path.metadata() else {
        return true;
    };
    let user = geteuid();
    let is_member = || {
        [getgid(), getegid()]
            .into_iter()
            .chain(getgroups().unwrap_or_default())
            .any(|group| group.as_raw() == file.gid())
    };
    let relevant = if user.is_root() {
        0o111
    } else if user.as_raw() == file.uid() {
        0o100
    } else if is_member() {
        0o010
    } else {
        0o001
    };
    file.mode() & relevant != 0
}

#[cfg(not(unix))]
fn is_executable(_: &Path) -> bool {
    true
}

impl<'a> Cop<'a> for ScriptPermission {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let path = Path::new(cx.path());
        if cx.is_stdin()
            || !cx.src.raw.starts_with("#!")
            || is_executable(Path::new(&cx.all.absolute(path)))
        {
            return;
        }
        if let Some(shebang) = cx.comments.first() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let message = format!("Script file {name} doesn't have execute permission.");
            cx.offense(*shebang, message);
        }
    }
}
