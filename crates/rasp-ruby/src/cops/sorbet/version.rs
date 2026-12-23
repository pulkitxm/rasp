use crate::cop::Cx;

fn parts(version: &str) -> impl Iterator<Item = u32> {
    version.split('.').map(|part| part.parse().unwrap_or(0))
}

fn sorbet_version<'a>(cx: &Cx<'a>) -> Option<&'a str> {
    let gems = cx.all.gem_versions_in_target()?;
    gems.get("sorbet-static").map(|gem| gem.version.as_str())
}

pub(super) fn is_sorbet_locked(cx: &Cx<'_>) -> bool {
    sorbet_version(cx).is_some()
}

pub(super) fn is_sorbet_at_least(cx: &Cx<'_>, version: &str) -> bool {
    sorbet_version(cx).is_some_and(|locked| parts(locked).ge(parts(version)))
}
