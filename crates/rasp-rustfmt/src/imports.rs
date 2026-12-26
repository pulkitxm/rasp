/*! Ported from `src/tools/rustfmt/src/imports.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt;

use core::hash::{Hash, Hasher};

use itertools::Itertools;

use crate::bug::{self, Cut};
use crate::syntax::ast::{self, UseTreeKind};
use crate::syntax::span::{BytePos, DUMMY_SP, Ident, Span, kw, sym};

use crate::comment::combine_strs_with_missing_comments;
use crate::config::ImportGranularity;
use crate::config::options::{DefinitiveListTactic, SeparatorTactic};
use crate::config::{Edition, IndentStyle, StyleEdition};
use crate::lists::{
    ListFormatting, ListItem, Separator, definitive_tactic, itemize_list, write_list,
};
use crate::rewrite::{Rewrite, RewriteContext, RewriteErrorExt, RewriteResult};
use crate::shape::Shape;
use crate::sort::version_sort;
use crate::source_map::SnippetProvider;
use crate::spanned::Spanned;
use crate::syntax::session::current_edition;
use crate::used::Used;
use crate::utils::{is_same_visibility, mk_sp, rewrite_ident};
use crate::visitor::FmtVisitor;

pub(crate) fn path_to_imported_ident(path: &ast::Path) -> Ident {
    path.segments.last().map_or_else(
        || {
            bug::report();
            Ident::new(kw::Underscore, path.span)
        },
        |segment| segment.ident,
    )
}

fn module_prefix(path: &[UseSegment]) -> &[UseSegment] {
    path.cut(..path.len().saturating_sub(1).max(1))
}

impl FmtVisitor<'_> {
    pub(crate) fn format_import(&mut self, item: &ast::Item, tree: &ast::UseTree) {
        let span = item.span();
        let shape = self.shape();
        let rw = UseTree::from_ast(
            &self.get_context(),
            tree,
            None,
            Some(item.vis.clone()),
            Some(item.span.lo()),
            Some(item.attrs.clone()),
        )
        .rewrite_top_level(&self.get_context(), shape)
        .ok();
        match rw {
            Some(ref s) if s.is_empty() => {
                let prev_span = mk_sp(self.last_pos, span.lo());
                let trimmed_snippet = self.snippet(prev_span).trim_end();
                let span_end = self.last_pos + BytePos::from_usize(trimmed_snippet.len());
                self.format_missing(span_end);
                if self.buffer.ends_with('\n') {
                    self.buffer.pop();
                    self.line_number = self.line_number.minus(1);
                }
                self.last_pos = span.hi();
            }
            Some(ref s) => {
                self.format_missing_with_indent(span.lo());
                self.push_str(s);
                self.last_pos = span.hi();
            }
            None => {
                self.format_missing_with_indent(span.lo());
                self.format_missing(span.hi());
            }
        }
    }
}

#[derive(Clone, Eq, Hash, PartialEq)]
pub(crate) enum UseSegmentKind {
    Ident(String, Option<String>),
    Slf(Option<String>),
    Super(Option<String>),
    Crate(Option<String>),
    Glob,
    List(Vec<UseTree>),
}

#[derive(Clone, Eq, PartialEq)]
pub(crate) struct UseSegment {
    pub(crate) kind: UseSegmentKind,
    pub(crate) style_edition: StyleEdition,
}

#[derive(Clone)]
pub(crate) struct UseTree {
    pub(crate) path: Vec<UseSegment>,
    pub(crate) span: Span,
    pub(crate) list_item: Option<ListItem>,
    visibility: Option<ast::Visibility>,
    attrs: Option<ast::AttrVec>,
}

impl PartialEq for UseTree {
    fn eq(&self, other: &UseTree) -> bool {
        self.path == other.path
    }
}
impl Eq for UseTree {}

impl Spanned for UseTree {
    fn span(&self) -> Span {
        let lo = if let Some(ref attrs) = self.attrs {
            attrs.iter().next().map_or(self.span.lo(), |a| a.span.lo())
        } else {
            self.span.lo()
        };
        mk_sp(lo, self.span.hi())
    }
}

impl UseSegment {
    fn remove_alias(&self) -> UseSegment {
        let kind = match self.kind {
            UseSegmentKind::Ident(ref s, _) => UseSegmentKind::Ident(s.clone(), None),
            UseSegmentKind::Slf(_) => UseSegmentKind::Slf(None),
            UseSegmentKind::Super(_) => UseSegmentKind::Super(None),
            UseSegmentKind::Crate(_) => UseSegmentKind::Crate(None),
            _ => return self.clone(),
        };
        UseSegment {
            kind,
            style_edition: self.style_edition,
        }
    }

    fn equal_except_alias(&self, other: &Self) -> bool {
        match (&self.kind, &other.kind) {
            (UseSegmentKind::Ident(s1, _), UseSegmentKind::Ident(s2, _)) => s1 == s2,
            (UseSegmentKind::Slf(_), UseSegmentKind::Slf(_))
            | (UseSegmentKind::Super(_), UseSegmentKind::Super(_))
            | (UseSegmentKind::Crate(_), UseSegmentKind::Crate(_))
            | (UseSegmentKind::Glob, UseSegmentKind::Glob) => true,
            (UseSegmentKind::List(list1), UseSegmentKind::List(list2)) => list1 == list2,
            _ => false,
        }
    }

    fn get_alias(&self) -> Option<&str> {
        match &self.kind {
            UseSegmentKind::Ident(_, a)
            | UseSegmentKind::Slf(a)
            | UseSegmentKind::Super(a)
            | UseSegmentKind::Crate(a) => a.as_deref(),
            _ => None,
        }
    }

    fn from_path_segment(
        context: &RewriteContext<'_>,
        path_seg: &ast::PathSegment,
        modsep: bool,
    ) -> Option<UseSegment> {
        let name = rewrite_ident(context, path_seg.ident);
        if name.is_empty() {
            return None;
        }
        let kind = match name {
            "self" => UseSegmentKind::Slf(None),
            "super" => UseSegmentKind::Super(None),
            "crate" => UseSegmentKind::Crate(None),
            _ => {
                let separator = if modsep { "::" } else { "" };
                UseSegmentKind::Ident(format!("{separator}{name}"), None)
            }
        };

        Some(UseSegment {
            kind,
            style_edition: context.config.style_edition(),
        })
    }

    fn contains_comment(&self) -> bool {
        if let UseSegmentKind::List(list) = &self.kind {
            list.iter().any(UseTree::contains_comment)
        } else {
            false
        }
    }
}

pub(crate) fn normalize_use_trees_with_granularity(
    use_trees: Vec<UseTree>,
    import_granularity: ImportGranularity,
    snippets: &SnippetProvider,
) -> Vec<UseTree> {
    let shared_prefix = match import_granularity {
        ImportGranularity::Item => return flatten_use_trees(use_trees, ImportGranularity::Item),
        ImportGranularity::Preserve => return use_trees,
        ImportGranularity::Crate => SharedPrefix::Crate,
        ImportGranularity::Module => SharedPrefix::Module,
        ImportGranularity::One => SharedPrefix::One,
    };

    let mut result = Vec::with_capacity(use_trees.len());
    for use_tree in use_trees {
        let is_visible = use_tree.is_visible();
        let merge_by = MergeBy {
            shared_prefix,
            used: if is_visible {
                Used::Everywhere
            } else {
                Used::Here(snippets.used_functions_and_macros())
            },
        };
        let merges_like = |a: &[UseSegment], b: &[UseSegment]| MergeBy {
            shared_prefix,
            used: if is_visible
                && shared_prefix != SharedPrefix::One
                && names_a_crate(a, b, snippets)
            {
                Used::Here(snippets.used_functions_and_macros())
            } else {
                merge_by.used
            },
        };
        if use_tree.contains_comment() || use_tree.attrs.is_some() {
            result.push(use_tree);
            continue;
        }

        for mut flattened in use_tree.flatten(import_granularity) {
            if let Some(tree) = result.iter_mut().find(|tree| {
                tree.share_prefix(&flattened, merge_by)
                    && (shared_prefix == SharedPrefix::One || {
                        let used = merges_like(&tree.path, &flattened.path).used;
                        !would_lose_a_function(&tree.path, &flattened.path, used)
                    })
            }) {
                let merge_by = merges_like(&tree.path, &flattened.path);
                tree.merge(&flattened, merge_by);
            } else {
                if shared_prefix == SharedPrefix::Module {
                    flattened = flattened.nest_trailing_self();
                }
                result.push(flattened);
            }
        }
    }
    result
}

fn flatten_use_trees(
    use_trees: Vec<UseTree>,
    import_granularity: ImportGranularity,
) -> Vec<UseTree> {
    use_trees
        .into_iter()
        .flat_map(|tree| tree.flatten(import_granularity))
        .map(UseTree::nest_trailing_self)
        .unique()
        .collect()
}

impl fmt::Debug for UseTree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Debug for UseSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.kind, f)
    }
}

impl fmt::Display for UseSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.kind, f)
    }
}

impl Hash for UseSegment {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.kind.hash(state);
    }
}

impl fmt::Debug for UseSegmentKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for UseSegmentKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            UseSegmentKind::Glob => write!(f, "*"),
            UseSegmentKind::Ident(ref s, Some(ref alias)) => write!(f, "{s} as {alias}"),
            UseSegmentKind::Ident(ref s, None) => write!(f, "{s}"),
            UseSegmentKind::Slf(..) => write!(f, "self"),
            UseSegmentKind::Super(..) => write!(f, "super"),
            UseSegmentKind::Crate(..) => write!(f, "crate"),
            UseSegmentKind::List(ref list) => {
                write!(f, "{{")?;
                for (i, item) in list.iter().enumerate() {
                    if i != 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{item}")?;
                }
                write!(f, "}}")
            }
        }
    }
}
impl fmt::Display for UseTree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, segment) in self.path.iter().enumerate() {
            if i != 0 {
                write!(f, "::")?;
            }
            write!(f, "{segment}")?;
        }
        Ok(())
    }
}

impl UseTree {
    pub(crate) fn rewrite_top_level(
        &self,
        context: &RewriteContext<'_>,
        shape: Shape,
    ) -> RewriteResult {
        let vis = self.visibility.as_ref().map_or(Cow::from(""), |vis| {
            crate::utils::format_visibility(context, vis)
        });
        let use_str = self
            .rewrite_result(context, shape.offset_left(vis.len(), self.span())?)
            .map(|s| {
                if s.is_empty() {
                    s
                } else {
                    format!("{vis}use {s};")
                }
            })?;
        match self.attrs {
            Some(ref attrs) if !attrs.is_empty() => {
                let attr_str = attrs.rewrite_result(context, shape)?;
                let lo = attrs.last().unknown_error()?.span.hi();
                let hi = self.span.lo();
                let span = mk_sp(lo, hi);

                let allow_extend = if let [attr] = attrs.as_slice() {
                    let line_len = attr_str.len().plus(1).plus(use_str.len());
                    !attr.is_doc_comment() && context.config.inline_attribute_width() >= line_len
                } else {
                    false
                };

                combine_strs_with_missing_comments(
                    context,
                    &attr_str,
                    &use_str,
                    span,
                    shape,
                    allow_extend,
                )
            }
            _ => Ok(use_str),
        }
    }

    fn from_path(path: Vec<UseSegment>, span: Span) -> UseTree {
        UseTree {
            path,
            span,
            list_item: None,
            visibility: None,
            attrs: None,
        }
    }

    pub(crate) fn from_ast_with_normalization(
        context: &RewriteContext<'_>,
        item: &ast::Item,
    ) -> Option<UseTree> {
        match item.kind {
            ast::ItemKind::Use(ref use_tree) => Some(
                UseTree::from_ast(
                    context,
                    use_tree,
                    None,
                    Some(item.vis.clone()),
                    Some(item.span.lo()),
                    if item.attrs.is_empty() {
                        None
                    } else {
                        Some(item.attrs.clone())
                    },
                )
                .normalize(),
            ),
            _ => None,
        }
    }

    fn from_ast(
        context: &RewriteContext<'_>,
        a: &ast::UseTree,
        list_item: Option<ListItem>,
        visibility: Option<ast::Visibility>,
        opt_lo: Option<BytePos>,
        attrs: Option<ast::AttrVec>,
    ) -> UseTree {
        let span = if let Some(lo) = opt_lo {
            mk_sp(lo, a.hi_span().hi())
        } else {
            a.span()
        };
        let mut result = UseTree {
            path: vec![],
            span,
            list_item,
            visibility,
            attrs,
        };

        let leading_modsep =
            context.config.edition() >= Edition::Edition2018 && a.prefix.is_global();

        let mut modsep = leading_modsep;

        for p in &a.prefix.segments {
            if let Some(use_segment) = UseSegment::from_path_segment(context, p, modsep) {
                result.path.push(use_segment);
                modsep = false;
            }
        }

        let style_edition = context.config.style_edition();

        match a.kind {
            UseTreeKind::Glob(_) => {
                if a.prefix.segments.len() == 1 && leading_modsep {
                    let kind = UseSegmentKind::Ident(String::new(), None);
                    result.path.push(UseSegment {
                        kind,
                        style_edition,
                    });
                }
                result.path.push(UseSegment {
                    kind: UseSegmentKind::Glob,
                    style_edition,
                });
            }
            UseTreeKind::Nested {
                items: ref list, ..
            } => {
                let items = itemize_list(
                    context.snippet_provider,
                    list.iter().map(|tree| &tree.inner),
                    "}",
                    ",",
                    |tree| tree.prefix.span.lo(),
                    |tree| tree.hi_span().hi(),
                    |_| Ok(String::new()),
                    context.snippet_provider.span_after(a.span(), "{"),
                    a.hi_span().hi(),
                    false,
                );

                if a.prefix.segments.len() == 1 && leading_modsep {
                    let kind = UseSegmentKind::Ident(String::new(), None);
                    result.path.push(UseSegment {
                        kind,
                        style_edition,
                    });
                }
                let kind = UseSegmentKind::List(
                    list.iter()
                        .zip(items)
                        .map(|(t, list_item)| {
                            Self::from_ast(context, &t.inner, Some(list_item), None, None, None)
                        })
                        .collect(),
                );
                result.path.push(UseSegment {
                    kind,
                    style_edition,
                });
            }
            UseTreeKind::Simple(ref rename) => {
                let name = if a.prefix.segments.len() == 2 && leading_modsep {
                    context.snippet(a.prefix.span).to_owned()
                } else {
                    rewrite_ident(context, path_to_imported_ident(&a.prefix)).to_owned()
                };
                let alias = rename.and_then(|ident| {
                    if ident.name == sym::underscore_imports {
                        Some("_".to_owned())
                    } else if ident == path_to_imported_ident(&a.prefix) {
                        None
                    } else {
                        Some(rewrite_ident(context, ident).to_owned())
                    }
                });
                let kind = match name.as_ref() {
                    "self" => UseSegmentKind::Slf(alias),
                    "super" => UseSegmentKind::Super(alias),
                    "crate" => UseSegmentKind::Crate(alias),
                    _ => UseSegmentKind::Ident(name, alias),
                };

                let segment = UseSegment {
                    kind,
                    style_edition,
                };

                result.path.pop();
                result.path.push(segment);
            }
        }
        result
    }

    pub(crate) fn normalize(mut self) -> UseTree {
        let Some(mut last) = self.path.pop() else {
            bug::report();
            return self;
        };

        match last.kind {
            _ if self.attrs.is_some() => (),
            UseSegmentKind::List(ref items) if items.is_empty() => {
                self.path = vec![];
                return self;
            }
            UseSegmentKind::Slf(None) if self.path.is_empty() && self.visibility.is_some() => {
                self.path = vec![];
                return self;
            }
            _ => (),
        }

        if let UseSegmentKind::Slf(None) = last.kind
            && let Some(second_last) = self.path.pop()
        {
            if matches!(second_last.kind, UseSegmentKind::Slf(_)) {
                self.path.push(second_last);
            } else {
                self.path.push(second_last);
                return self;
            }
        }

        if let UseSegmentKind::Slf(Some(ref rename)) = last.kind
            && let Some(UseSegment {
                kind: UseSegmentKind::Ident(_, old_rename @ None),
                ..
            }) = self.path.last_mut()
        {
            *old_rename = Some(rename.clone());
            return self;
        }

        if let UseSegmentKind::List(ref list) = last.kind
            && let [tree] = list.as_slice()
            && tree.to_string() != "self"
            && !tree.has_comment()
        {
            for seg in &tree.path {
                self.path.push(seg.clone());
            }
            return self.normalize();
        }

        if let UseSegmentKind::List(items) = last.kind {
            let mut items = items
                .into_iter()
                .map(UseTree::normalize)
                .collect::<Vec<_>>();
            sort_imports(&mut items);
            items.dedup();
            last = UseSegment {
                kind: UseSegmentKind::List(items),
                style_edition: last.style_edition,
            };
        }

        self.path.push(last);
        self
    }

    fn has_comment(&self) -> bool {
        self.list_item.as_ref().is_some_and(ListItem::has_comment)
    }

    fn contains_comment(&self) -> bool {
        self.has_comment() || self.path.iter().any(UseSegment::contains_comment)
    }

    fn same_visibility(&self, other: &UseTree) -> bool {
        match (&self.visibility, &other.visibility) {
            (
                Some(ast::Visibility {
                    kind: ast::VisibilityKind::Inherited,
                    ..
                })
                | None,
                None,
            )
            | (
                None,
                Some(ast::Visibility {
                    kind: ast::VisibilityKind::Inherited,
                    ..
                }),
            ) => true,
            (Some(a), Some(b)) => is_same_visibility(a, b),
            _ => false,
        }
    }

    fn is_visible(&self) -> bool {
        self.visibility
            .as_ref()
            .is_some_and(|visibility| !matches!(visibility.kind, ast::VisibilityKind::Inherited))
    }

    fn share_prefix(&self, other: &UseTree, merge_by: MergeBy<'_>) -> bool {
        if self.path.is_empty()
            || other.path.is_empty()
            || self.attrs.is_some()
            || self.contains_comment()
            || !self.same_visibility(other)
        {
            false
        } else {
            match merge_by.shared_prefix {
                SharedPrefix::Crate => self.path.first() == other.path.first(),
                SharedPrefix::Module => module_prefix(&self.path) == module_prefix(&other.path),
                SharedPrefix::One => true,
            }
        }
    }

    fn flatten(self, import_granularity: ImportGranularity) -> Vec<UseTree> {
        if self.contains_comment() {
            return vec![self];
        }
        let path = self.path.clone();
        let Some((last, prefix)) = path.split_last() else {
            return vec![self];
        };
        match &last.kind {
            UseSegmentKind::List(items) => {
                if let [tree] = items.as_slice()
                    && let [segment] = tree.path.as_slice()
                    && let UseSegmentKind::Slf(..) = segment.kind
                {
                    return vec![self];
                }
                let mut result = vec![];
                for nested_use_tree in items {
                    for flattened in &mut nested_use_tree.clone().flatten(import_granularity) {
                        let mut new_path = prefix.to_vec();
                        new_path.append(&mut flattened.path);
                        result.push(UseTree {
                            path: new_path,
                            span: self.span,
                            list_item: None,
                            visibility: self.visibility.clone(),
                            attrs: match import_granularity {
                                ImportGranularity::Item => self.attrs.clone(),
                                _ => None,
                            },
                        });
                    }
                }

                result
            }
            _ => vec![self],
        }
    }

    fn merge(&mut self, other: &UseTree, merge_by: MergeBy<'_>) {
        let mut prefix = 0;
        for (a, b) in self.path.iter().zip(other.path.iter()) {
            if (prefix == 0 && a.equal_except_alias(b)) || a == b {
                prefix = prefix.plus(1);
            } else {
                break;
            }
        }
        if let Some(new_path) = merge_rest(&self.path, &other.path, prefix, merge_by) {
            self.path = new_path;
            self.span = self.span.to(other.span);
        }
    }

    fn nest_trailing_self(mut self) -> UseTree {
        if let Some(self_segment) = self
            .path
            .pop_if(|segment| matches!(segment.kind, UseSegmentKind::Slf(..)))
        {
            let style_edition = self_segment.style_edition;
            let kind = UseSegmentKind::List(vec![UseTree::from_path(vec![self_segment], DUMMY_SP)]);
            self.path.push(UseSegment {
                kind,
                style_edition,
            });
        }
        self
    }
}

fn names_a_crate(a: &[UseSegment], b: &[UseSegment], snippets: &SnippetProvider) -> bool {
    let (([only], [_, _, ..]) | ([_, _, ..], [only])) = (a, b) else {
        return false;
    };
    let UseSegmentKind::Ident(name, _) = &only.kind else {
        return false;
    };
    let name = name.strip_prefix("r#").unwrap_or(name);
    current_edition() >= Edition::Edition2018
        && snippets
            .defined_functions_and_macros()
            .is_some_and(|names| !names.contains(name))
}

fn would_lose_a_function(a: &[UseSegment], b: &[UseSegment], used: Used<'_>) -> bool {
    let (([only], [first, _, ..]) | ([first, _, ..], [only])) = (a, b) else {
        return false;
    };
    match &only.kind {
        UseSegmentKind::Ident(name, alias) => {
            only.equal_except_alias(first) && used.may_be_a_function(alias.as_ref().unwrap_or(name))
        }
        _ => false,
    }
}

fn merge_rest(
    a: &[UseSegment],
    b: &[UseSegment],
    mut len: usize,
    merge_by: MergeBy<'_>,
) -> Option<Vec<UseSegment>> {
    if a.len() == len && b.len() == len {
        return None;
    }
    let (Some(first_a), Some(first_b)) = (a.first(), b.first()) else {
        bug::report();
        return None;
    };
    if let Some(segment) = a.get(len)
        && b.len() != len
    {
        let style_edition = segment.style_edition;
        if let UseSegmentKind::List(ref list) = segment.kind {
            let mut list = list.clone();
            merge_use_trees_inner(
                &mut list,
                UseTree::from_path(b.cut(len..).to_vec(), DUMMY_SP),
                merge_by,
            );
            let mut new_path = b.cut(..len).to_vec();
            let kind = UseSegmentKind::List(list);
            new_path.push(UseSegment {
                kind,
                style_edition,
            });
            return Some(new_path);
        }
    } else if len == 1 && !would_lose_a_function(a, b, merge_by.used) {
        let (common, rest) = if a.len() == len {
            (first_a, b.cut(1..))
        } else {
            (first_b, a.cut(1..))
        };
        let kind = UseSegmentKind::Slf(common.get_alias().map(ToString::to_string));
        let style_edition = first_a.style_edition;
        let mut list = vec![UseTree::from_path(
            vec![UseSegment {
                kind,
                style_edition,
            }],
            DUMMY_SP,
        )];
        match rest {
            [
                UseSegment {
                    kind: UseSegmentKind::List(rest_list),
                    ..
                },
            ] => list.extend(rest_list.clone()),
            _ => list.push(UseTree::from_path(rest.to_vec(), DUMMY_SP)),
        }
        return Some(vec![
            first_b.clone(),
            UseSegment {
                kind: UseSegmentKind::List(list),
                style_edition,
            },
        ]);
    } else {
        len = len.minus(1);
    }
    let mut list = vec![
        UseTree::from_path(a.cut(len..).to_vec(), DUMMY_SP),
        UseTree::from_path(b.cut(len..).to_vec(), DUMMY_SP),
    ];
    list.sort();
    list.dedup();
    let mut new_path = b.cut(..len).to_vec();
    let kind = UseSegmentKind::List(list);
    let style_edition = first_a.style_edition;
    new_path.push(UseSegment {
        kind,
        style_edition,
    });
    Some(new_path)
}

fn merge_use_trees_inner(trees: &mut Vec<UseTree>, use_tree: UseTree, merge_by: MergeBy<'_>) {
    struct SimilarTree<'a> {
        similarity: usize,
        path_len: usize,
        tree: &'a mut UseTree,
    }

    let similar_trees = trees.iter_mut().filter_map(|tree| {
        if tree.share_prefix(&use_tree, merge_by)
            && !would_lose_a_function(&tree.path, &use_tree.path, merge_by.used)
        {
            let similarity = if merge_by.shared_prefix == SharedPrefix::One {
                tree.path
                    .iter()
                    .zip(&use_tree.path)
                    .take_while(|(a, b)| a.equal_except_alias(b))
                    .count()
            } else {
                0
            };

            let path_len = tree.path.len();
            Some(SimilarTree {
                similarity,
                path_len,
                tree,
            })
        } else {
            None
        }
    });

    if use_tree.path.len() == 1 && merge_by.shared_prefix == SharedPrefix::Crate {
        if let Some(tree) = similar_trees.min_by_key(|tree| tree.path_len)
            && tree.path_len == 1
        {
            return;
        }
    } else if merge_by.shared_prefix == SharedPrefix::One {
        if let Some(sim_tree) = similar_trees.max_by_key(|tree| tree.similarity)
            && sim_tree.similarity > 0
        {
            sim_tree.tree.merge(&use_tree, merge_by);
            return;
        }
    } else if let Some(sim_tree) = similar_trees.max_by_key(|tree| tree.path_len)
        && sim_tree.path_len > 1
    {
        sim_tree.tree.merge(&use_tree, merge_by);
        return;
    }
    trees.push(use_tree);
    trees.sort();
    trees.dedup();
}

pub(crate) fn sort_imports(trees: &mut [UseTree]) {
    let length = |tree: &UseTree| {
        let names = tree.path.iter().map(|segment| match &segment.kind {
            UseSegmentKind::Ident(name, _) => name.len(),
            _ => 0,
        });
        names.sum::<usize>()
    };
    let longest = trees.iter().map(length).max().unwrap_or_default();
    if bug::enter_text(trees.len().times(longest)) {
        trees.sort();
    }
}

impl Hash for UseTree {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.path.hash(state);
    }
}

impl PartialOrd for UseSegment {
    fn partial_cmp(&self, other: &UseSegment) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialOrd for UseTree {
    fn partial_cmp(&self, other: &UseTree) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for UseSegment {
    fn cmp(&self, other: &UseSegment) -> Ordering {
        use self::UseSegmentKind::{Crate, Glob, Ident, List, Slf, Super};

        fn is_upper_snake_case(s: &str) -> bool {
            s.chars()
                .all(|c| c.is_uppercase() || c == '_' || c.is_numeric())
        }

        match (&self.kind, &other.kind) {
            (Slf(a), Slf(b)) | (Super(a), Super(b)) | (Crate(a), Crate(b)) => match (a, b) {
                (Some(sa), Some(sb)) => {
                    if self.style_edition >= StyleEdition::Edition2024 {
                        version_sort(sa.trim_start_matches("r#"), sb.trim_start_matches("r#"))
                    } else {
                        a.cmp(b)
                    }
                }
                (_, _) => a.cmp(b),
            },
            (Glob, Glob) => Ordering::Equal,
            (Ident(pia, aa), Ident(pib, ab)) => {
                let (ia, ib) = if self.style_edition >= StyleEdition::Edition2024 {
                    (pia.trim_start_matches("r#"), pib.trim_start_matches("r#"))
                } else {
                    (pia.as_str(), pib.as_str())
                };

                let ident_ord = if self.style_edition >= StyleEdition::Edition2024 {
                    version_sort(ia, ib)
                } else {
                    fn sorting_key(ident: &str) -> (bool, bool, &str) {
                        (
                            is_upper_snake_case(ident),
                            ident.starts_with(char::is_uppercase),
                            ident,
                        )
                    }

                    sorting_key(ia).cmp(&sorting_key(ib))
                };

                if ident_ord != Ordering::Equal {
                    return ident_ord;
                }
                match (aa, ab) {
                    (None, Some(_)) => Ordering::Less,
                    (Some(_), None) => Ordering::Greater,
                    (Some(aas), Some(abs)) => {
                        if self.style_edition >= StyleEdition::Edition2024 {
                            version_sort(aas.trim_start_matches("r#"), abs.trim_start_matches("r#"))
                        } else {
                            aas.cmp(abs)
                        }
                    }
                    (None, None) => Ordering::Equal,
                }
            }
            (List(a), List(b)) => a.iter().cmp(b.iter()),
            (Slf(_), _) => Ordering::Less,
            (_, Slf(_)) => Ordering::Greater,
            (Super(_), _) => Ordering::Less,
            (_, Super(_)) => Ordering::Greater,
            (Crate(_), _) => Ordering::Less,
            (_, Crate(_)) => Ordering::Greater,
            (Ident(..), _) => Ordering::Less,
            (_, Ident(..)) => Ordering::Greater,
            (Glob, _) => Ordering::Less,
            (_, Glob) => Ordering::Greater,
        }
    }
}
impl Ord for UseTree {
    fn cmp(&self, other: &UseTree) -> Ordering {
        for (a, b) in self.path.iter().zip(other.path.iter()) {
            let ord = a.cmp(b);
            if ord != Ordering::Equal && a.remove_alias().cmp(&b.remove_alias()) != Ordering::Equal
            {
                return ord;
            }
        }

        self.path.len().cmp(&other.path.len())
    }
}

fn rewrite_nested_use_tree(
    context: &RewriteContext<'_>,
    use_tree_list: &[UseTree],
    shape: Shape,
) -> RewriteResult {
    let mut list_items = Vec::with_capacity(use_tree_list.len());
    let nested_shape = match context.config.imports_indent() {
        IndentStyle::Block => shape
            .block_indent(context.config.tab_spaces())
            .with_max_width(context.config)
            .sub_width_opt(1)
            .unknown_error()?,
        IndentStyle::Visual => shape.visual_indent(0),
    };
    for use_tree in use_tree_list {
        if let Some(mut list_item) = use_tree.list_item.clone() {
            list_item.item = use_tree.rewrite_result(context, nested_shape);
            list_items.push(list_item);
        } else {
            list_items.push(ListItem::from_str(
                use_tree.rewrite_result(context, nested_shape)?,
            ));
        }
    }
    let has_nested_list = use_tree_list.iter().any(|use_segment| {
        use_segment
            .path
            .last()
            .is_some_and(|last_segment| matches!(last_segment.kind, UseSegmentKind::List(..)))
    });

    let remaining_width = if has_nested_list {
        0
    } else {
        shape.width.saturating_sub(2)
    };

    let tactic = definitive_tactic(
        &list_items,
        context.config.imports_layout(),
        Separator::Comma,
        remaining_width,
    );

    let ends_with_newline = context.config.imports_indent() == IndentStyle::Block
        && tactic != DefinitiveListTactic::Horizontal;
    let trailing_separator = if ends_with_newline {
        context.config.trailing_comma()
    } else {
        SeparatorTactic::Never
    };
    let fmt = ListFormatting::new(nested_shape, context.config)
        .tactic(tactic)
        .trailing_separator(trailing_separator)
        .ends_with_newline(ends_with_newline)
        .preserve_newline(true)
        .nested(has_nested_list);

    let list_str = write_list(&list_items, &fmt)?;

    let result = if (list_str.contains('\n')
        || list_str.len() > remaining_width
        || tactic == DefinitiveListTactic::Vertical)
        && context.config.imports_indent() == IndentStyle::Block
    {
        format!(
            "{{\n{}{}\n{}}}",
            nested_shape.indent.to_string(context.config),
            list_str,
            shape.indent.to_string(context.config)
        )
    } else {
        format!("{{{list_str}}}")
    };

    Ok(result)
}

impl Rewrite for UseSegment {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        Ok(match self.kind {
            UseSegmentKind::Ident(ref ident, Some(ref rename)) => {
                format!("{ident} as {rename}")
            }
            UseSegmentKind::Ident(ref ident, None) => ident.clone(),
            UseSegmentKind::Slf(Some(ref rename)) => format!("self as {rename}"),
            UseSegmentKind::Slf(None) => "self".to_owned(),
            UseSegmentKind::Super(Some(ref rename)) => format!("super as {rename}"),
            UseSegmentKind::Super(None) => "super".to_owned(),
            UseSegmentKind::Crate(Some(ref rename)) => format!("crate as {rename}"),
            UseSegmentKind::Crate(None) => "crate".to_owned(),
            UseSegmentKind::Glob => "*".to_owned(),
            UseSegmentKind::List(ref use_tree_list) => rewrite_nested_use_tree(
                context,
                use_tree_list,
                shape
                    .offset_left_opt(1)
                    .and_then(|s| s.sub_width_opt(1))
                    .unknown_error()?,
            )?,
        })
    }
}

impl Rewrite for UseTree {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, mut shape: Shape) -> RewriteResult {
        let mut result = String::with_capacity(256);
        let mut iter = self.path.iter().peekable();
        while let Some(segment) = iter.next() {
            let segment_str = segment.rewrite_result(context, shape)?;
            result.push_str(&segment_str);
            if iter.peek().is_some() {
                result.push_str("::");
                shape = shape.offset_left(segment_str.len().plus(2), self.span())?;
            }
        }
        Ok(result)
    }
}

#[derive(Copy, Clone)]
struct MergeBy<'a> {
    shared_prefix: SharedPrefix,
    used: Used<'a>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum SharedPrefix {
    Crate,
    Module,
    One,
}
