use std::path::Path;

use serde_json::Value as Json;

pub(super) type Globs = (Vec<String>, Vec<String>);

const EVERYTHING: [&str; 3] = ["**", "**/*", "./**"];
pub(super) const TAKEN_BACK: (&str, &str) = (
    "any of these settings",
    "one of the globs of `includes` takes files back in that an earlier one leaves out, which rasp.toml cannot say; write the settings into it by hand",
);

pub(super) const UNCLEAR: &str = "two lists of globs have to match at once, so write into rasp.toml by hand which files are left";

pub(super) fn takes_back<'c>(places: impl Iterator<Item = &'c Json>) -> bool {
    places
        .filter_map(|place| place.get("includes")?.as_array())
        .any(|globs| {
            let globs: Vec<&str> = globs.iter().filter_map(Json::as_str).collect();
            globs.iter().enumerate().any(|(at, glob)| {
                let mut earlier = globs.iter().take(at).filter_map(|it| it.strip_prefix('!'));
                !glob.starts_with('!') && earlier.any(|left_out| may_meet(left_out, glob))
            })
        })
}

fn may_meet(one: &str, other: &str) -> bool {
    match (first_folder(one), first_folder(other)) {
        (Some(one), Some(other)) => one == other,
        _ => true,
    }
}

fn first_folder(glob: &str) -> Option<&str> {
    let bare = glob.trim_start_matches('!').trim_start_matches("./");
    let first = bare.split('/').next()?;
    (!first.contains(['*', '?', '[', '{'])).then_some(first)
}

#[derive(Debug)]
pub(super) struct Unclear;

pub(super) fn inside(outer: &Globs, inner: Globs) -> Result<Option<Globs>, Unclear> {
    let (mut files, mut exclude) = inner;
    if files.is_empty() {
        files.clone_from(&outer.0);
    } else if !outer.0.is_empty() {
        let mut both = Vec::new();
        for one in &files {
            for other in &outer.0 {
                let glob = meet(one, other)?;
                both.extend(glob.filter(|glob| !both.contains(glob)));
            }
        }
        if both.is_empty() {
            return Ok(None);
        }
        files = both;
    }
    for glob in &outer.1 {
        if !exclude.contains(glob) {
            exclude.push(glob.clone());
        }
    }
    Ok(Some((files, exclude)))
}

fn is_plain(part: &str) -> bool {
    !part.contains(['*', '?', '[', '{'])
}

fn meet(one: &str, other: &str) -> Result<Option<String>, Unclear> {
    let folder = |glob| str::strip_suffix(glob, "/**").filter(|folder| is_plain(folder));
    let top = |glob| str::strip_prefix(glob, "./").filter(|name| !name.contains('/'));
    let any = |glob| str::strip_prefix(glob, "**/");
    for (one, other) in [(one, other), (other, one)] {
        if one == other {
            return Ok(Some(one.to_owned()));
        }
        if let Some(folder) = folder(one) {
            if other.starts_with(&format!("{folder}/")) {
                return Ok(Some(other.to_owned()));
            }
            if top(other).is_some() {
                return Ok(None);
            }
            if let Some(rest) = any(other) {
                let (first, _) = rest.split_once('/').unwrap_or(("", rest));
                if is_plain(first) && folder.split('/').all(|part| part != first) {
                    return Ok(Some(format!("{folder}/{other}")));
                }
            }
        }
        if let (Some(name), Some(rest)) = (top(one), any(other))
            && name == rest
        {
            return Ok(Some(one.to_owned()));
        }
    }
    let ending = |glob| {
        let ending = top(glob).or_else(|| any(glob))?.strip_prefix('*')?;
        (is_plain(ending) && ending.starts_with('.')).then_some(ending)
    };
    let is_apart = match (ending(one), ending(other)) {
        (Some(one), Some(other)) => !one.ends_with(other) && !other.ends_with(one),
        _ => !may_meet(one, other),
    };
    if is_apart { Ok(None) } else { Err(Unclear) }
}

fn at_any_depth(glob: &str) -> Vec<String> {
    if glob.starts_with("**") {
        return vec![glob.to_owned()];
    }
    let glob = glob.trim_end_matches('/');
    let deep = glob
        .rsplit_once('/')
        .filter(|(folder, name)| name.starts_with("*.") && !folder.ends_with("**"))
        .map_or_else(
            || format!("**/{glob}"),
            |(folder, name)| format!("**/{folder}/**/{name}"),
        );
    let name = glob.rsplit('/').next().unwrap_or(glob);
    if name.contains('*') {
        return vec![deep];
    }
    let inside = format!("{deep}/**");
    vec![deep, inside]
}

pub(super) fn of_biome<'c>(places: impl Iterator<Item = &'c Json>) -> Globs {
    let mut files = Vec::new();
    let mut exclude = Vec::new();
    for place in places {
        for (key, is_out) in [("includes", false), ("include", false), ("ignore", true)] {
            let listed = place.get(key).and_then(Json::as_array);
            let globs = listed.into_iter().flatten().filter_map(Json::as_str);
            let globs: Vec<&str> = globs.collect();
            let is_everything = globs.iter().any(|glob| EVERYTHING.contains(glob));
            for glob in globs {
                let bare = glob.trim_start_matches('!');
                let list = if is_out || bare.len() < glob.len() {
                    &mut exclude
                } else if is_everything {
                    continue;
                } else {
                    &mut files
                };
                let bare = bare.trim_start_matches("./");
                if key != "includes" {
                    list.extend(at_any_depth(bare));
                    continue;
                }
                let names_files = bare.contains(['.', '*', '?']) && !bare.starts_with("**");
                list.push(if key == "includes" && names_files && !bare.contains('/') {
                    format!("./{bare}")
                } else {
                    bare.to_owned()
                });
                let name = bare.rsplit('/').next().unwrap_or(bare);
                let is_a_pattern = name.contains('*') && Path::new(name).extension().is_some();
                if !bare.ends_with('*') && !is_a_pattern {
                    list.push(format!("{}/**", bare.trim_end_matches('/')));
                }
            }
        }
    }
    (files, exclude)
}

pub(super) const ALL: &str = "**/*";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    takes: bool,
    glob: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Places {
    takes_all: bool,
    steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Block {
    pub(super) files: Vec<String>,
    pub(super) exclude: Vec<String>,
}

fn with_what_is_below(glob: String) -> Vec<String> {
    let name = glob.rsplit('/').next().unwrap_or(&glob);
    let is_a_pattern = name.contains('*') && Path::new(name).extension().is_some();
    if glob.ends_with("**") || is_a_pattern {
        return vec![glob];
    }
    let below = format!("{}/**", glob.trim_end_matches('/'));
    vec![glob, below]
}

fn names_files_only(glob: &str) -> bool {
    let name = glob.rsplit('/').next().unwrap_or(glob);
    glob.starts_with("**/") && !name.is_empty() && !name.contains('*')
}

enum Both {
    Glob(String),
    Nothing,
    Unclear,
}

fn folder_of(glob: &str) -> Option<&str> {
    let folder = glob.strip_suffix("/**")?;
    let is_plain = !folder.contains(['*', '?', '[', '{', '!']) && !folder.starts_with('.');
    (is_plain && !folder.is_empty()).then_some(folder)
}

fn in_folder(glob: &str, folder: &str) -> Both {
    if glob.starts_with("**/") {
        return Both::Glob(format!("{folder}/{glob}"));
    }
    if glob.starts_with("./") {
        return Both::Nothing;
    }
    let mut own = glob.split('/');
    for part in folder.split('/') {
        match own.next() {
            Some(name) if name == part => {}
            Some(name) if !name.contains(['*', '?', '[', '{', '\\']) => return Both::Nothing,
            _ => return Both::Unclear,
        }
    }
    match own.next() {
        Some(_) => Both::Glob(glob.to_owned()),
        None => Both::Nothing,
    }
}

fn in_both(left: &str, right: &str) -> Both {
    if left == right || right == ALL {
        return Both::Glob(left.to_owned());
    }
    if left == ALL {
        return Both::Glob(right.to_owned());
    }
    for (glob, other) in [(left, right), (right, left)] {
        if let Some(folder) = folder_of(other) {
            let both = in_folder(glob, folder);
            if !matches!(both, Both::Unclear) {
                return both;
            }
        }
    }
    Both::Unclear
}

impl Block {
    pub(super) fn within(&self, outer: &Self) -> (Self, Vec<String>) {
        let mut files = Vec::new();
        let mut unclear = Vec::new();
        for glob in &self.files {
            for other in &outer.files {
                match in_both(glob, other) {
                    Both::Glob(both) => files.push(both),
                    Both::Nothing => {}
                    Both::Unclear => unclear.push(glob.clone()),
                }
            }
        }
        unclear.dedup();
        files.extend(unclear.iter().cloned());
        let exclude = [self.exclude.as_slice(), &outer.exclude].concat();
        (Self { files, exclude }, unclear)
    }
}

impl Places {
    pub(super) fn read(place: Option<&Json>) -> Self {
        Self::of(place, false)
    }

    pub(super) fn of_files(place: Option<&Json>) -> Self {
        Self::of(place, true)
    }

    fn of(place: Option<&Json>, is_of_files: bool) -> Self {
        let listed = |key: &str| {
            let globs = place.and_then(|place| place.get(key)?.as_array());
            let globs = globs.into_iter().flatten().filter_map(Json::as_str);
            globs.collect::<Vec<_>>()
        };
        let includes = listed("includes");
        let older = listed("include");
        let mut places = Self {
            takes_all: includes.is_empty() && older.is_empty(),
            steps: Vec::new(),
        };
        for glob in includes {
            let bare = glob.trim_start_matches('!');
            let takes = bare.len() == glob.len();
            if EVERYTHING.contains(&bare) {
                places = Self {
                    takes_all: takes,
                    steps: Vec::new(),
                };
            } else if takes || !bare.starts_with("./") {
                let glob = bare.trim_start_matches("./").to_owned();
                places.steps.push(Step { takes, glob });
            }
        }
        for (globs, takes) in [(older, true), (listed("ignore"), false)] {
            for glob in globs {
                if EVERYTHING.contains(&glob) {
                    places.takes_all = takes;
                    continue;
                }
                let bare = glob.trim_start_matches("./");
                let globs = if names_files_only(bare) && (takes || !is_of_files) {
                    let names_a_file = takes || Path::new(bare).extension().is_some();
                    names_a_file.then(|| bare.to_owned()).into_iter().collect()
                } else {
                    let globs = at_any_depth(bare).into_iter().flat_map(with_what_is_below);
                    let mut globs: Vec<String> = globs.collect();
                    globs.dedup();
                    globs
                };
                let globs = globs.into_iter().map(|glob| Step { takes, glob });
                places.steps.extend(globs);
            }
        }
        places
    }

    pub(super) const fn is_everywhere(&self) -> bool {
        self.takes_all && self.steps.is_empty()
    }

    pub(super) fn only_leaves_out(&self) -> bool {
        self.takes_all && self.steps.iter().all(|step| !step.takes)
    }

    pub(super) fn ignored(&self) -> Vec<String> {
        let first = (!self.takes_all).then(|| "*".to_owned());
        let steps = self.steps.iter().map(|step| {
            let sign = if step.takes { "!" } else { "" };
            let root = if step.glob.starts_with("**/") {
                ""
            } else {
                "/"
            };
            format!("{sign}{root}{}", step.glob)
        });
        first.into_iter().chain(steps).collect()
    }

    pub(super) fn runs(&self) -> Vec<(bool, Vec<String>)> {
        let same = |left: &Step, right: &Step| left.takes == right.takes;
        self.steps
            .chunk_by(same)
            .filter_map(|run| {
                let takes = run.first()?.takes;
                let globs = run.iter().flat_map(|step| {
                    let glob = if step.glob.contains('/') {
                        step.glob.clone()
                    } else {
                        format!("./{}", step.glob)
                    };
                    if takes {
                        vec![glob]
                    } else {
                        with_what_is_below(glob)
                    }
                });
                Some((takes, globs.collect()))
            })
            .collect()
    }

    pub(super) fn blocks(&self) -> Vec<Block> {
        let mut blocks: Vec<Block> = Vec::new();
        if self.takes_all {
            blocks.push(Block {
                files: vec![ALL.to_owned()],
                exclude: Vec::new(),
            });
        }
        for (takes, globs) in self.runs() {
            if takes {
                blocks.push(Block {
                    files: globs,
                    exclude: Vec::new(),
                });
            } else {
                for block in &mut blocks {
                    block.exclude.extend(globs.iter().cloned());
                }
            }
        }
        blocks
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{ALL, Block, Places};

    fn places(place: &serde_json::Value) -> Places {
        Places::read(Some(place))
    }

    #[test]
    fn a_list_keeps_its_order_so_that_the_last_match_wins() {
        let list = places(&json!({ "includes": ["**", "!gen/**", "gen/keep.ts"] }));
        assert_eq!(list.ignored(), ["/gen/**", "!/gen/keep.ts"]);
        let all = [ALL.to_owned()];
        let block = |files: &[String], exclude: &[&str]| Block {
            files: files.to_vec(),
            exclude: exclude.iter().map(|glob| (*glob).to_owned()).collect(),
        };
        let kept = ["gen/keep.ts".to_owned()];
        assert_eq!(list.blocks(), [block(&all, &["gen/**"]), block(&kept, &[])]);
    }

    #[test]
    fn a_glob_without_a_folder_stands_for_the_top_only() {
        let list = places(&json!({ "includes": ["*.ts", "!a.ts", "**/b.js"] }));
        assert_eq!(list.ignored(), ["*", "!/*.ts", "/a.ts", "!**/b.js"]);
        let files: Vec<_> = list.blocks().into_iter().map(|block| block.files).collect();
        assert_eq!(files, [["./*.ts"], ["**/b.js"]]);
    }

    #[test]
    fn the_older_keys_reach_every_depth_and_leave_out_last() {
        let list = places(&json!({ "ignore": ["gen", "*.min.js"] }));
        assert!(list.only_leaves_out());
        assert_eq!(list.ignored(), ["**/gen", "**/gen/**", "**/*.min.js"]);
    }

    #[test]
    fn a_folder_behind_two_stars_is_left_out_under_files_only() {
        let place = json!({ "ignore": ["**/gen", "**/a.ts"] });
        assert_eq!(places(&place).ignored(), ["**/a.ts"]);
        let of_files = Places::of_files(Some(&place)).ignored();
        assert_eq!(of_files, ["**/gen", "**/gen/**", "**/a.ts", "**/a.ts/**"]);
        let list = places(&json!({ "include": ["**/gen"] }));
        assert_eq!(list.ignored(), ["*", "!**/gen"]);
    }

    #[test]
    fn a_block_inside_of_another_reaches_only_the_files_of_both() {
        let block = |files: &[&str], exclude: &[&str]| Block {
            files: files.iter().map(|glob| (*glob).to_owned()).collect(),
            exclude: exclude.iter().map(|glob| (*glob).to_owned()).collect(),
        };
        let outer = block(&["src/**"], &["src/gen/**"]);
        for (own, both) in [
            ("**/*.test.ts", &["src/**/*.test.ts"][..]),
            ("src/a/**", &["src/a/**"]),
            ("src/a.ts", &["src/a.ts"]),
            ("**/*", &["src/**"]),
            ("tests/**", &[]),
            ("./*.ts", &[]),
        ] {
            let (found, unclear) = block(&[own], &["b.ts"]).within(&outer);
            assert_eq!(found, block(both, &["b.ts", "src/gen/**"]), "{own}");
            assert!(unclear.is_empty(), "{own}");
        }
        let (found, _) = block(&["src/**"], &[]).within(&block(&["src/a/**", "lib/**"], &[]));
        assert_eq!(found, block(&["src/a/**"], &[]));
        let (found, unclear) = block(&["*/a.ts"], &[]).within(&outer);
        assert_eq!(found.files, ["*/a.ts"]);
        assert_eq!(unclear, ["*/a.ts"]);
    }

    #[test]
    fn a_list_that_only_leaves_out_takes_nothing() {
        let list = places(&json!({ "includes": ["!gen"] }));
        assert_eq!(list.blocks(), []);
        assert_eq!(list.ignored(), ["*", "/gen"]);
        assert!(Places::read(None).is_everywhere());
        assert!(places(&json!({ "includes": ["**"] })).is_everywhere());
    }
}
