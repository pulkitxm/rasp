use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use super::environment::Environment;
use super::loader::{Context, Loader, defaults};
use super::path::{dirname, expand, slashes};
use super::{Config, ConfigError, Map, Options};

pub(super) fn current_dir() -> String {
    std::env::current_dir().map_or_else(|_| "/".to_owned(), |dir| slashes(&dir))
}

type Loaded = Result<Arc<Config>, ConfigError>;

struct State {
    paths: HashMap<String, Option<String>>,
    configs: HashMap<Option<String>, Arc<Config>>,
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
            paths: HashMap::new(),
            configs: HashMap::new(),
            extensions: Vec::new(),
            defaults: defaults(&context),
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
        let context = &self.context;
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let state = &mut *state;
        let path = self.path_for(dir, state);
        if let Some(loaded) = state.configs.get(&path) {
            return Ok(Arc::clone(loaded));
        }
        let loader = Loader::new(context, &mut state.extensions, &mut state.defaults);
        let loaded = Arc::new(match &path {
            Some(path) => loader.config(path)?,
            None => loader.default_config()?,
        });
        state.configs.insert(path, Arc::clone(&loaded));
        Ok(loaded)
    }
}
