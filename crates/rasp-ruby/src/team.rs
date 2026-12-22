use std::collections::HashMap;

use crate::ast::Node;
use crate::comment_config::CommentConfig;
use crate::config::Config;
use crate::cop::{BoxCop, CopDef, Cx, Offense, Options, Status, is_correcting};
use crate::file::SourceFile;
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub(crate) const SCRIPT_PERMISSION: &str = "Lint/ScriptPermission";

#[derive(Debug, Default)]
struct Dispatch {
    on: Vec<Vec<usize>>,
    after: Vec<Vec<usize>>,
    named: HashMap<&'static str, Vec<usize>>,
    after_named: HashMap<&'static str, Vec<usize>>,
}

impl Dispatch {
    fn new(cops: &[&'static CopDef]) -> Self {
        let mut dispatch = Self {
            on: vec![Vec::new(); Kind::ALL.len()],
            after: vec![Vec::new(); Kind::ALL.len()],
            ..Self::default()
        };
        for (index, cop) in cops.iter().enumerate() {
            for (kinds, all, named) in [
                (cop.kinds, &mut dispatch.on, &mut dispatch.named),
                (cop.after, &mut dispatch.after, &mut dispatch.after_named),
            ] {
                for &kind in kinds {
                    if cop.methods.is_empty() || !kind.is_call() {
                        all[kind as usize].push(index);
                    }
                }
                if kinds.iter().any(|kind| kind.is_call()) {
                    for method in cop.methods {
                        named.entry(method).or_default().push(index);
                    }
                }
            }
        }
        dispatch
    }
}

struct Walk<'a, 'r> {
    dispatch: Dispatch,
    defs: &'r [&'static CopDef],
    cops: Vec<(BoxCop<'a>, Cx<'a>)>,
}

impl<'a> Walk<'a, '_> {
    fn run(&mut self, after: bool, node: Node<'a>) {
        let kind = node.kind();
        let (all, named) = if after {
            (&self.dispatch.after, &self.dispatch.after_named)
        } else {
            (&self.dispatch.on, &self.dispatch.named)
        };
        let named = if kind.is_call() && !named.is_empty() {
            named.get(node.method_name())
        } else {
            None
        };
        for &index in all[kind as usize].iter().chain(named.into_iter().flatten()) {
            let def = self.defs[index];
            let kinds = if after { def.after } else { def.kinds };
            if !kinds.contains(&kind) {
                continue;
            }
            let (cop, cx) = &mut self.cops[index];
            if after {
                cop.after_node(node, cx);
            } else {
                cop.on_node(node, cx);
            }
            cx.resume();
        }
    }

    fn walk(&mut self, node: Node<'a>) {
        self.run(false, node);
        for child in node.child_nodes() {
            self.walk(child);
        }
        self.run(true, node);
    }
}

pub type CopResult<'a> = (&'static CopDef, Vec<Offense>, Corrector<'a>);

#[must_use]
pub fn investigate<'a>(
    file: &'a SourceFile<'a>,
    defs: &[&'static CopDef],
    config: &'a Config,
    comments: &'a CommentConfig<'a>,
    options: Options,
) -> Vec<CopResult<'a>> {
    let cops = defs
        .iter()
        .map(|def| {
            let cx = Cx::new(file, def, config, comments, options);
            ((def.make)(&cx), cx)
        })
        .collect();
    let mut walk = Walk {
        dispatch: Dispatch::new(defs),
        defs,
        cops,
    };
    for (cop, cx) in &mut walk.cops {
        cop.on_new_investigation(cx);
        cx.resume();
    }
    if let Some(root) = file.root {
        walk.walk(root);
    }
    let mut out = Vec::with_capacity(defs.len());
    for ((mut cop, cx), def) in walk.cops.into_iter().zip(defs) {
        cop.on_investigation_end(&cx);
        drop(cop);
        let (offenses, corrector) = cx.finish();
        out.push((*def, offenses, corrector));
    }
    out
}

fn incompatible(first: &CopDef, second: &CopDef) -> bool {
    first.incompatible.contains(&second.name) || second.incompatible.contains(&first.name)
}

#[derive(Debug, Default)]
pub struct Pass {
    pub offenses: Vec<Offense>,
    pub corrected: Option<String>,
    pub make_executable: bool,
}

#[must_use]
pub fn pass<'a>(
    file: &'a SourceFile<'a>,
    defs: &[&'static CopDef],
    config: &'a Config,
    comments: &'a CommentConfig<'a>,
    options: Options,
) -> Pass {
    let (correcting, others): (Vec<_>, Vec<_>) = defs
        .iter()
        .partition(|def| is_correcting(def, config.for_badge(def.name), options));
    let results = investigate(file, &correcting, config, comments, options);
    let mut merged = Corrector::new(file.src);
    let mut applied: Vec<&CopDef> = Vec::new();
    let mut offenses = Vec::new();
    let mut make_executable = false;
    for (def, found, corrector) in results {
        make_executable |= def.name == SCRIPT_PERMISSION
            && found
                .iter()
                .any(|offense| offense.status != Status::Disabled);
        offenses.extend(found);
        if !corrector.is_empty() && !applied.iter().any(|other| incompatible(def, other)) {
            _ = merged.merge(&corrector);
            applied.push(def);
        }
    }
    if options.autocorrect && !merged.is_empty() {
        return Pass {
            offenses,
            corrected: Some(merged.process()),
            make_executable,
        };
    }
    for (_, found, _) in investigate(file, &others, config, comments, options) {
        offenses.extend(found);
    }
    Pass {
        offenses,
        corrected: None,
        make_executable,
    }
}
