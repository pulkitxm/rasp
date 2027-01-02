use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use rustc_hash::FxHashMap;

use super::environment::Environment;
use super::loader::{Context, Loader, defaults};
use super::path::{dirname, expand, slashes};
use super::standard::is_standard;
use super::{Config, ConfigError, Map, Options};

pub(super) fn current_dir() -> String {
    std::env::current_dir().map_or_else(|_| "/".to_owned(), |dir| slashes(&dir))
}

type Loaded = Result<Arc<Config>, ConfigError>;

struct State {
    paths: FxHashMap<String, Option<String>>,
    configs: FxHashMap<Option<String>, Loaded>,
    known: Option<Known>,
}

#[derive(Clone)]
struct Known {
    extensions: Vec<String>,
    defaults: Map,
}

pub struct ConfigStore {
    pub(super) context: Context,
    state: Mutex<State>,
}

impl ConfigStore {
    pub fn new(cwd: &Path, options: Options, environment: Environment) -> Self {
        let cwd = expand(&slashes(cwd), &current_dir());
        let context = Context::new(cwd, options, environment);
        let state = State {
            paths: FxHashMap::default(),
            configs: FxHashMap::default(),
            known: None,
        };
        Self {
            context,
            state: Mutex::new(state),
        }
    }

    pub fn for_file(&self, path: &Path) -> Loaded {
        self.for_dir(Path::new(dirname(&slashes(path))))
    }

    pub fn for_pwd(&self) -> Loaded {
        self.for_dir(Path::new(&self.context.cwd))
    }

    pub fn config_path(&self, path: &Path) -> Option<String> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        self.path_for(Path::new(dirname(&slashes(path))), &mut state)
    }

    fn path_for(&self, dir: &Path, state: &mut State) -> Option<String> {
        let context = &self.context;
        if let Some(config) = &context.options.config {
            Some(expand(&slashes(config), &context.cwd))
        } else if context.options.force_default_config {
            None
        } else {
            let dir = expand(&slashes(dir), &context.cwd);
            let find = |dir: &String| {
                let root = context.project_root.as_deref();
                context.environment.config_path(dir, &context.cwd, root)
            };
            state.paths.entry(dir).or_insert_with_key(find).clone()
        }
    }

    pub fn for_dir(&self, dir: &Path) -> Loaded {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let state = &mut *state;
        let known = match state.known.take() {
            Some(known) => known,
            None => self.start(state),
        };
        let path = self.path_for(dir, state);
        let loaded = match state.configs.get(&path) {
            Some(loaded) => loaded.clone(),
            None => {
                let loaded = self.load(path.as_deref(), &mut known.clone());
                state.configs.insert(path, loaded.clone());
                loaded
            }
        };
        state.known = Some(known);
        loaded
    }

    fn start(&self, state: &mut State) -> Known {
        let fresh = self.fresh();
        if self.context.options.beside_files {
            return fresh;
        }
        let mut known = fresh.clone();
        let path = self.path_for(Path::new(&self.context.cwd), state);
        let loaded = self.load(path.as_deref(), &mut known);
        let is_own = !path.as_deref().is_some_and(is_standard);
        let known = if loaded.is_ok() && is_own {
            known
        } else {
            fresh
        };
        state.configs.insert(path, loaded);
        known
    }

    fn fresh(&self) -> Known {
        Known {
            extensions: Vec::new(),
            defaults: defaults(&self.context),
        }
    }

    fn load(&self, path: Option<&str>, known: &mut Known) -> Loaded {
        let mut separate = path.is_some_and(is_standard).then(|| self.fresh());
        let known = separate.as_mut().unwrap_or(known);
        let loader = Loader::new(&self.context, &mut known.extensions, &mut known.defaults);
        let config = match path {
            Some(path) if is_standard(path) => loader.standard(path)?,
            Some(path) => loader.config(path)?,
            None => loader.default_config()?,
        };
        Ok(Arc::new(config))
    }
}
