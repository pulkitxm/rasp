use std::collections::HashMap;
use std::path::Path;

use super::erb::{self, Scope};
use super::path::{basename, dirname, expand, find_upwards, join, names, slashes};
use super::{standard, yaml};

const DOTFILE: &str = ".rubocop.yml";
const NEWEST_RUBY: &str = "4.0.0";

#[derive(Clone, Debug, Default)]
pub struct Environment {
    pub vars: HashMap<String, String>,
}

impl Environment {
    #[must_use]
    pub fn from_process() -> Self {
        let vars = std::env::vars_os()
            .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
            .collect();
        Self { vars }
    }

    pub(super) fn get(&self, name: &str) -> Option<&str> {
        let same = || {
            self.vars
                .iter()
                .find(|(key, _)| cfg!(windows) && key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value)
        };
        self.vars.get(name).or_else(same).map(String::as_str)
    }

    pub(super) fn home(&self) -> Option<String> {
        let name = if cfg!(windows) && !self.vars.contains_key("HOME") {
            "USERPROFILE"
        } else {
            "HOME"
        };
        self.get(name).map(|home| slashes(Path::new(home)))
    }

    pub(super) fn expand(&self, path: &str, base: &str) -> String {
        match (path.strip_prefix('~'), self.home()) {
            (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
                expand(&format!("{home}{rest}"), base)
            }
            _ => expand(path, base),
        }
    }

    pub(super) fn config_path(&self, dir: &str, cwd: &str, root: Option<&str>) -> Option<String> {
        let nested = || {
            let dir = join(root?, ".config");
            existing(join(&dir, DOTFILE)).or_else(|| existing(join(&dir, "rubocop/config.yml")))
        };
        let depth = |path: &String| dirname(path).len();
        let own = find_upwards(DOTFILE, dir, root).next();
        let own = own.map(|path| (depth(&path), path));
        let own = own.or_else(|| Some((root?.len(), nested()?)));
        let standard = find_upwards(standard::FILE, dir, None).next();
        own.filter(|(own, _)| standard.as_ref().is_none_or(|other| *own >= depth(other)))
            .map(|(_, path)| path)
            .or(standard)
            .or_else(|| existing(join(&self.home()?, DOTFILE)))
            .or_else(|| {
                let dir = self.get("XDG_CONFIG_HOME").unwrap_or("~/.config");
                existing(join(&self.expand(dir, cwd), "rubocop/config.yml"))
            })
    }

    pub(super) fn cache_root(&self, cwd: &str, root: Option<&str>) -> Option<String> {
        let configured = || {
            let text = rasp_write::own_utf8(Path::new(&self.config_path(cwd, cwd, root)?))?;
            if !text.contains("CacheRootDirectory") {
                return None;
            }
            let scope = Scope {
                environment: self,
                cwd,
            };
            let document = yaml::parse(&erb::render(&text, &scope).text).ok()?;
            let value = document.value.get("AllCops")?.get("CacheRootDirectory")?;
            value.as_str().map(ToOwned::to_owned)
        };
        let base = self
            .get("RUBOCOP_CACHE_ROOT")
            .map(ToOwned::to_owned)
            .or_else(configured)
            .or_else(|| Some(join(self.get("XDG_CACHE_HOME")?, &user_id()?)))
            .or_else(|| {
                let home = std::fs::canonicalize(self.home()?).ok()?;
                Some(join(&slashes(&home), ".cache"))
            })?;
        Some(expand(&join(&base, "rubocop_cache"), cwd))
    }

    pub(super) fn bundle_paths(&self, gemfile_dir: &str) -> Vec<String> {
        let settings = rasp_write::own_utf8(Path::new(&join(gemfile_dir, ".bundle/config")))
            .and_then(|text| yaml::parse(&text).ok());
        let configured = self.get("BUNDLE_PATH").map(ToOwned::to_owned).or_else(|| {
            settings?
                .value
                .get("BUNDLE_PATH")?
                .as_str()
                .map(ToOwned::to_owned)
        });
        let path = self.expand(
            configured.as_deref().unwrap_or("vendor/bundle"),
            gemfile_dir,
        );
        children(&join(&path, "ruby"))
    }

    pub(super) fn gem_paths(&self, cwd: &str) -> Vec<String> {
        let mut paths: Vec<String> = Vec::new();
        for name in ["GEM_HOME", "GEM_PATH"] {
            let dirs = self.get(name).map(std::env::split_paths);
            paths.extend(dirs.into_iter().flatten().map(|dir| slashes(&dir)));
        }
        let mut installed = self.active_ruby(cwd);
        if installed.is_empty() {
            installed = [
                "/var/lib/gems",
                "/usr/lib/ruby/gems",
                "/usr/share/ruby/gems",
                "/usr/share/rubygems-integration",
                "/usr/local/lib/ruby/gems",
                "/opt/homebrew/lib/ruby/gems",
            ]
            .iter()
            .flat_map(|dir| children(dir))
            .collect();
        }
        if let Some(home) = self.home() {
            for dir in [".local/share/gem/ruby", ".gem/ruby"] {
                paths.extend(children(&join(&home, dir)).into_iter().filter(|dir| {
                    installed.is_empty()
                        || installed
                            .iter()
                            .any(|other| basename(other) == basename(dir))
                }));
            }
        }
        paths.extend(installed);
        paths
    }

    pub(super) fn ruby_version(&self, cwd: &str) -> String {
        let is_version = |name: &&str| {
            name.split('.').count() >= 3 && name.starts_with(|c: char| c.is_ascii_digit())
        };
        let installed = self.active_ruby(cwd);
        let installed = installed.iter().map(|dir| basename(dir)).find(is_version);
        let written = find_upwards(".ruby-version", cwd, None)
            .next()
            .and_then(|file| rasp_write::own_utf8(Path::new(&file)));
        let written = written
            .as_deref()
            .map(|text| text.trim().trim_start_matches("ruby-"));
        installed
            .or_else(|| written.filter(is_version))
            .unwrap_or(NEWEST_RUBY)
            .to_owned()
    }

    fn active_ruby(&self, cwd: &str) -> Vec<String> {
        let gems = |prefix: &str| children(&join(prefix, "lib/ruby/gems"));
        let program = if cfg!(windows) { "ruby.exe" } else { "ruby" };
        let on_path = self
            .get("PATH")
            .into_iter()
            .flat_map(std::env::split_paths)
            .filter_map(|dir| std::fs::canonicalize(dir.join(program)).ok())
            .map(|ruby| gems(dirname(dirname(&slashes(&ruby)))))
            .find(|dirs| !dirs.is_empty());
        if let Some(dirs) = on_path {
            return dirs;
        }
        let home = self.home().unwrap_or_default();
        let rbenv = self
            .get("RBENV_ROOT")
            .map_or_else(|| join(&home, ".rbenv"), ToOwned::to_owned);
        let wanted = self
            .get("RBENV_VERSION")
            .map(ToOwned::to_owned)
            .or_else(|| {
                let file = find_upwards(".ruby-version", cwd, None).next();
                let file = file.unwrap_or_else(|| join(&rbenv, "version"));
                rasp_write::own_utf8(Path::new(&file))
            });
        let versions: Vec<String> = [
            join(&rbenv, "versions"),
            join(&home, ".asdf/installs/ruby"),
            join(&home, ".local/share/mise/installs/ruby"),
            join(&home, ".rubies"),
            "/opt/rubies".to_owned(),
        ]
        .iter()
        .flat_map(|dir| children(dir))
        .collect();
        let bare = |name: &str| name.trim().trim_start_matches("ruby-").to_owned();
        let exact: Vec<String> = versions
            .iter()
            .filter(|dir| {
                wanted
                    .as_ref()
                    .is_some_and(|name| bare(name) == bare(basename(dir)))
            })
            .cloned()
            .collect();
        let chosen = if exact.is_empty() { versions } else { exact };
        chosen.iter().flat_map(|dir| gems(dir)).collect()
    }
}

fn existing(path: String) -> Option<String> {
    rasp_write::may_exist(Path::new(&path)).then_some(path)
}

fn children(dir: &str) -> Vec<String> {
    names(dir)
        .into_iter()
        .map(|name| join(dir, &name))
        .collect()
}

#[cfg(unix)]
fn user_id() -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let probe = std::fs::metadata("/proc/self")
        .or_else(|_| std::fs::metadata(std::env::var_os("HOME").unwrap_or_default()));
    Some(probe.ok()?.uid().to_string())
}

#[cfg(not(unix))]
fn user_id() -> Option<String> {
    Some("0".to_owned())
}
