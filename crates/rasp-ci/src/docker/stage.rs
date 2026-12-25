use std::collections::{HashMap, HashSet};

use super::ast::{Dockerfile, Image, Kind};

#[derive(Debug, Clone, Copy)]
pub(super) struct Stage<'f> {
    pub(super) line: usize,
    pub(super) first: usize,
    pub(super) end: usize,
    pub(super) image: &'f Image,
    pub(super) parent: Option<usize>,
    pub(super) namesake: Option<usize>,
    pub(super) used: bool,
}

pub(super) fn stages(file: &Dockerfile) -> Vec<Stage<'_>> {
    let mut stages: Vec<Stage<'_>> = Vec::new();
    let mut aliases: HashMap<&str, usize> = HashMap::new();
    let mut names: HashMap<&str, usize> = HashMap::new();
    for (index, instruction) in file.instructions.iter().enumerate() {
        let Kind::From(image) = &instruction.kind else {
            continue;
        };
        if let Some(previous) = stages.last_mut() {
            previous.end = index;
        }
        let parent = aliases.get(image.name.as_str()).copied();
        let namesake = names.get(image.name.as_str()).copied();
        let stage = Stage {
            line: instruction.line,
            first: index,
            end: file.instructions.len(),
            image,
            parent,
            namesake,
            used: false,
        };
        let own = stages.len();
        if let Some(alias) = &image.alias {
            _ = aliases.insert(alias, own);
        }
        _ = names.insert(image.alias.as_deref().unwrap_or(&image.name), own);
        stages.push(stage);
    }
    let last = stages.last().map(|stage| stage.image);
    let bases: HashSet<&str> = stages
        .iter()
        .map(|stage| stage.image.name.as_str())
        .collect();
    for stage in &mut stages {
        let referenced = stage
            .image
            .alias
            .as_ref()
            .is_some_and(|alias| bases.contains(alias.as_str()));
        stage.used = referenced || last == Some(stage.image);
    }
    stages
}
