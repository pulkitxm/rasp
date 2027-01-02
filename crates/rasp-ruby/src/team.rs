use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::{FxHashMap, FxHashSet};

use crate::ast::{LocKey, Node};
use crate::comment_config::CommentConfig;
use crate::config::Config;
use crate::cop::{BoxCop, CopDef, Cx, Failure, Offense, Options, Status, is_correcting};
use crate::file::SourceFile;
use crate::kind::Kind;
use crate::meaning::fingerprint;
use crate::parse::parse;
use crate::rewriter::Corrector;
use crate::source::{Range, Source};

pub(crate) const SCRIPT_PERMISSION: &str = "Lint/ScriptPermission";

#[derive(Debug, Default)]
struct Dispatch {
    on: Vec<Vec<usize>>,
    after: Vec<Vec<usize>>,
    named: FxHashMap<&'static str, Vec<usize>>,
    after_named: FxHashMap<&'static str, Vec<usize>>,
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
            cx.resume(Some(node));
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

#[derive(Debug)]
pub struct CopResult<'a> {
    pub def: &'static CopDef,
    pub offenses: Vec<Offense>,
    pub corrector: Corrector<'a>,
    pub failures: Vec<Failure>,
}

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
        cx.resume(None);
    }
    if let Some(root) = file.root {
        walk.walk(root);
    }
    let mut out = Vec::with_capacity(defs.len());
    for ((mut cop, cx), def) in walk.cops.into_iter().zip(defs) {
        cop.on_investigation_end(&cx);
        drop(cop);
        let (offenses, corrector, failures) = cx.finish();
        out.push(CopResult {
            def,
            offenses,
            corrector,
            failures,
        });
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
    pub failures: Vec<Failure>,
}

#[must_use]
pub fn pass<'a>(
    file: &'a SourceFile<'a>,
    defs: &[&'static CopDef],
    config: &'a Config,
    comments: &'a CommentConfig<'a>,
    options: Options,
    keep_valid: bool,
) -> Pass {
    let (correcting, others): (Vec<_>, Vec<_>) = defs
        .iter()
        .partition(|def| is_correcting(def, config.for_badge(def.name), options));
    let results = investigate(file, &correcting, config, comments, options);
    let make_executable = results.iter().any(|result| {
        result.def.name == SCRIPT_PERMISSION
            && result
                .offenses
                .iter()
                .any(|offense| offense.status != Status::Disabled)
    });
    let corrected = options
        .autocorrect
        .then(|| {
            let results: Vec<&CopResult<'a>> = if options.safe && options.keep_code {
                keeping_the_layout_meaning(file, &results, config)
            } else {
                results.iter().collect()
            };
            corrected(file, &results, config, options.keep_code, keep_valid)
        })
        .flatten();
    let is_corrected = corrected.is_some();
    let mut pass = Pass {
        corrected,
        make_executable,
        ..Pass::default()
    };
    let rest = if is_corrected {
        Vec::new()
    } else {
        investigate(file, &others, config, comments, options)
    };
    for result in results.into_iter().chain(rest) {
        pass.offenses.extend(result.offenses);
        pass.failures.extend(result.failures);
    }
    pass
}

const CHANGE_BRACKETS: [&str; 4] = [
    "Layout/SpaceInsideParens",
    "Style/RedundantBegin",
    "Style/RedundantParentheses",
    "Style/TernaryParentheses",
];

#[derive(Default)]
struct Rewritten {
    ends: BTreeMap<usize, usize>,
    insertions: BTreeSet<usize>,
}

impl Rewritten {
    fn of(result: &CopResult<'_>) -> Self {
        let mut rewritten = Self::default();
        if result.def.department() == "Layout" {
            return rewritten;
        }
        for (begin, end, _) in result.corrector.edits() {
            if begin < end {
                _ = rewritten.ends.insert(begin, end);
            } else {
                _ = rewritten.insertions.insert(begin);
            }
        }
        rewritten
    }

    fn is_inside(&self, begin: usize, end: usize) -> bool {
        let before = self.ends.range(..end).next_back();
        before.is_some_and(|(_, &last)| last > begin)
    }

    fn overlaps(&self, other: &Self) -> bool {
        let mut spans = other.ends.iter();
        let mut insertions = other.insertions.iter();
        spans.any(|(&begin, &end)| {
            self.is_inside(begin, end) || self.insertions.range(begin + 1..end).next().is_some()
        }) || insertions.any(|&at| self.is_inside(at, at))
    }

    fn extend(&mut self, other: Self) {
        self.ends.extend(other.ends);
        self.insertions.extend(other.insertions);
    }
}

fn merged<'a, 'r>(
    file: &'a SourceFile<'a>,
    results: impl Iterator<Item = &'r CopResult<'a>>,
    keep_code: bool,
) -> Corrector<'a>
where
    'a: 'r,
{
    let mut merged = Corrector::new(file.src);
    let mut applied: Vec<&CopDef> = Vec::new();
    let mut rewritten = Rewritten::default();
    let is_apart = |first: &CopDef, second: &CopDef| {
        let changes = |def: &CopDef| CHANGE_BRACKETS.contains(&def.name);
        incompatible(first, second) || (keep_code && changes(first) && changes(second))
    };
    for result in results {
        let CopResult { def, corrector, .. } = result;
        if !corrector.is_empty() && !applied.iter().any(|other| is_apart(def, other)) {
            let changes = if keep_code {
                Rewritten::of(result)
            } else {
                Rewritten::default()
            };
            if rewritten.overlaps(&changes) {
                continue;
            }
            if merged.merge(corrector).is_ok() {
                rewritten.extend(changes);
            }
            applied.push(def);
        }
    }
    merged
}

fn keeping_the_layout_meaning<'a, 'r>(
    file: &'a SourceFile<'a>,
    results: &'r [CopResult<'a>],
    config: &Config,
) -> Vec<&'r CopResult<'a>> {
    let changes_layout = |result: &CopResult<'a>| {
        result.def.department() == "Layout" && !result.corrector.is_empty()
    };
    if !results.iter().any(changes_layout) {
        return results.iter().collect();
    }
    let meaning = fingerprint(file.root);
    let keeps_meaning = |corrector: Corrector<'a>| {
        let source = file.src.read_alike(corrector.process());
        let parsed = parse(&source, config.target_ruby_version());
        parsed.is_valid() && fingerprint(parsed.tree.root()) == meaning
    };
    if keeps_meaning(merged(
        file,
        results.iter().filter(|result| changes_layout(result)),
        true,
    )) {
        return results.iter().collect();
    }
    let sound: Vec<_> = results
        .iter()
        .filter(|result| !changes_layout(result) || keeps_meaning(result.corrector.clone()))
        .collect();
    if keeps_meaning(merged(
        file,
        sound
            .iter()
            .copied()
            .filter(|result| changes_layout(result)),
        true,
    )) {
        return sound;
    }
    results
        .iter()
        .filter(|result| !changes_layout(result))
        .collect()
}

fn corrected<'a>(
    file: &'a SourceFile<'a>,
    results: &[&CopResult<'a>],
    config: &Config,
    keep_code: bool,
    keep_valid: bool,
) -> Option<String> {
    let changed = |corrector: Corrector<'a>| (!corrector.is_empty()).then(|| corrector.process());
    let is_sound = |corrector: &Corrector<'a>, text: &str| {
        let checks_texts = keep_code && !file.heredocs().is_empty();
        if !checks_texts && !keep_valid {
            return true;
        }
        let source = file.src.read_alike(text.to_owned());
        let parsed = parse(&source, config.target_ruby_version());
        (!keep_valid || parsed.is_valid())
            && (!checks_texts || keeps_heredocs(file, corrector, parsed.tree.root()))
    };
    let sound = |results: &[&CopResult<'a>]| {
        let corrector = merged(file, results.iter().copied(), keep_code);
        let text = changed(corrector.clone())?;
        is_sound(&corrector, &text).then_some(text)
    };
    if let Some(text) = sound(results) {
        return Some(text);
    }
    let mut results: Vec<_> = results.to_vec();
    results.retain(|result| {
        let text = changed(result.corrector.clone());
        text.is_some_and(|text| is_sound(&result.corrector, &text))
    });
    sound(&results).or_else(|| {
        if !keep_code {
            return None;
        }
        results.retain(|result| result.def.department() != "Layout");
        sound(&results)
    })
}

fn with_edits_inside(src: &Source, text: Range<'_>, edits: &[(usize, usize, String)]) -> String {
    let mut out = String::new();
    let mut at = text.begin_pos();
    let first = edits.partition_point(|(begin, _, _)| *begin < at);
    let inside = edits[first..]
        .iter()
        .take_while(|(begin, _, _)| *begin < text.end_pos())
        .filter(|(_, end, _)| *end > text.begin_pos());
    for (begin, end, inserted) in inside {
        if *begin < at || *end > text.end_pos() {
            return text.source().to_owned();
        }
        out += src.slice(at, *begin);
        out += inserted;
        at = *end;
    }
    out + src.slice(at, text.end_pos())
}

fn keeps_heredocs<'a>(
    file: &'a SourceFile<'a>,
    corrector: &Corrector<'a>,
    root: Option<Node<'_>>,
) -> bool {
    let edits = corrector.edits();
    let mut known: FxHashSet<String> = FxHashSet::default();
    for heredoc in file.heredocs() {
        known.insert(heredoc.body.source().to_owned());
        known.insert(with_edits_inside(file.src, heredoc.body, &edits));
    }
    let nodes = root.into_iter().flat_map(Node::each_node);
    let mut texts: Vec<_> = nodes
        .filter_map(|node| node.loc(LocKey::HeredocBody))
        .collect();
    texts.sort_by_key(|text| (text.begin_pos(), Reverse(text.end_pos())));
    let mut end_of_outer = 0;
    texts.iter().all(|text| {
        let is_inside_another = text.end_pos() <= end_of_outer;
        end_of_outer = end_of_outer.max(text.end_pos());
        is_inside_another || known.contains(text.source())
    })
}
