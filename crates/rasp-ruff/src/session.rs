use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Result, bail};
use ruff_python_ast::SourceType;
use ruff_workspace::FormatterSettings;
use ruff_workspace::resolver::{
    ResolvedFile, Resolver, RootProject, match_exclusion, project_files_in_path,
};

use crate::args::{Args, Command, ConfigArguments, FormatArguments};
use crate::reach::Reach;
use crate::{ExitStatus, commands, resolve, resolve_default_files};

pub struct Project {
    root: RootProject,
    cli: FormatArguments,
    config: ConfigArguments,
}

pub struct Found<'a> {
    project: &'a Project,
    paths: Vec<Result<ResolvedFile, ignore::Error>>,
    resolver: Resolver<'a>,
}

#[derive(Debug)]
pub struct Formatted {
    pub status: ExitStatus,
    pub attempted: usize,
    pub failed: usize,
    pub too_deep: Vec<PathBuf>,
    pub summary: Vec<u8>,
    pub repeatable: bool,
}

impl Formatted {
    pub(crate) const fn nothing() -> Self {
        Self {
            status: ExitStatus::Success,
            attempted: 0,
            failed: 0,
            too_deep: Vec::new(),
            summary: Vec::new(),
            repeatable: true,
        }
    }
}

pub struct DepthLimit {
    exceeded: fn(&Path, &str) -> bool,
    by: Mutex<Vec<PathBuf>>,
}

impl DepthLimit {
    pub fn new(exceeded: fn(&Path, &str) -> bool) -> Self {
        Self {
            exceeded,
            by: Mutex::default(),
        }
    }

    pub(crate) fn none() -> Self {
        Self::new(|_, _| false)
    }

    pub(crate) fn refuses(&self, path: &Path, text: &str) -> bool {
        let refused = (self.exceeded)(path, text);
        if refused {
            self.by.lock().unwrap().push(path.to_path_buf());
        }
        refused
    }

    pub(crate) fn take(&self) -> Vec<PathBuf> {
        let mut paths = std::mem::take(&mut *self.by.lock().unwrap());
        paths.sort_unstable();
        paths
    }
}

impl Project {
    pub(crate) fn new(
        mut cli: FormatArguments,
        config: ConfigArguments,
        root: RootProject,
    ) -> Self {
        cli.files = resolve_default_files(cli.files, false);
        Self { root, cli, config }
    }

    pub fn to_format(args: Args) -> Result<Self> {
        let (cli, config) = match args.command {
            Command::Format(command) => command.partition(args.global_options)?,
            _ => bail!("expected a format command"),
        };
        let root = resolve::resolve(&config, None)?;
        Ok(Self::new(cli, config, root))
    }

    pub fn find(&self) -> Result<Found<'_>> {
        let (paths, resolver) = project_files_in_path(&self.cli.files, &self.root, &self.config)?;
        Ok(Found {
            project: self,
            paths,
            resolver,
        })
    }
}

impl Found<'_> {
    pub fn reach(&self) -> Reach {
        Reach::of(&self.paths, &self.resolver)
    }

    pub fn formattable(&self) -> impl Iterator<Item = (&Path, &FormatterSettings)> {
        self.paths.iter().flatten().filter_map(|file| {
            let settings = self.resolver.resolve(file.path());
            let excluded = (settings.file_resolver.force_exclude || !file.is_root())
                && match_exclusion(file.path(), file.file_name(), &settings.formatter.exclude);
            (!excluded).then_some((file.path(), &settings.formatter))
        })
    }

    pub fn lintable(&self) -> impl Iterator<Item = &Path> {
        self.paths.iter().flatten().filter_map(|file| {
            let settings = self.resolver.resolve(file.path());
            let excluded = (settings.file_resolver.force_exclude || !file.is_root())
                && match_exclusion(file.path(), file.file_name(), &settings.linter.exclude);
            (!excluded).then_some(file.path())
        })
    }

    pub fn markdown_named_as_python(&self) -> HashSet<PathBuf> {
        self.paths
            .iter()
            .flatten()
            .filter(|file| file.is_root())
            .map(ResolvedFile::path)
            .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
            .filter(|path| {
                let mapped = &self.resolver.resolve(path).formatter.extension;
                matches!(mapped.get_source_type(path), SourceType::Python(_))
            })
            .map(Path::to_path_buf)
            .collect()
    }

    pub fn retain(&mut self, keep: impl Fn(&Path) -> bool) {
        self.paths
            .retain(|file| file.as_ref().map_or(true, |file| keep(file.path())));
    }

    pub fn format(self, limit: &DepthLimit, out: &mut (dyn Write + Send)) -> Result<Formatted> {
        let Project { root, cli, config } = self.project;
        commands::format::format(
            cli,
            config,
            self.paths,
            &self.resolver,
            root.project.settings.output_format,
            limit,
            out,
        )
    }
}
