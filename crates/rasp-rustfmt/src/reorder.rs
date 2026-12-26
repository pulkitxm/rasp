/*! Ported from `src/tools/rustfmt/src/reorder.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::cmp::Ordering;

use crate::bug::Cut;
use crate::syntax::ast::{self, attr};
use crate::syntax::span::{BytePos, Span, sym};

use crate::config::StyleEdition;
use crate::config::{Config, GroupImportsTactic};
use crate::imports::{UseSegmentKind, UseTree, normalize_use_trees_with_granularity, sort_imports};
use crate::items::{is_mod_decl, rewrite_extern_crate, rewrite_mod};
use crate::lists::{ListFormatting, ListItem, itemize_list, write_list};
use crate::rewrite::{RewriteContext, RewriteError, RewriteResult};
use crate::shape::Shape;
use crate::sort::version_sort;
use crate::spanned::Spanned;
use crate::utils::{contains_skip, mk_sp};
use crate::visitor::FmtVisitor;

fn compare_items(a: &ast::Item, b: &ast::Item, context: &RewriteContext<'_>) -> Ordering {
    let style_edition = context.config.style_edition();
    match (&a.kind, &b.kind) {
        (&ast::ItemKind::Mod(_, a_ident, _), &ast::ItemKind::Mod(_, b_ident, _)) => {
            if style_edition <= StyleEdition::Edition2024 {
                a_ident.as_str().cmp(&b_ident.as_str())
            } else {
                version_sort(&a_ident.as_str(), &b_ident.as_str())
            }
        }
        (
            &ast::ItemKind::ExternCrate(ref a_name, a_ident),
            &ast::ItemKind::ExternCrate(ref b_name, b_ident),
        ) => {
            let a_orig_name = a_name.unwrap_or(a_ident.name);
            let b_orig_name = b_name.unwrap_or(b_ident.name);
            let result = if style_edition <= StyleEdition::Edition2024 {
                a_orig_name.as_str().cmp(&b_orig_name.as_str())
            } else {
                version_sort(&a_orig_name.as_str(), &b_orig_name.as_str())
            };
            if result != Ordering::Equal {
                return result;
            }

            match (a_name, b_name) {
                (Some(..), None) => Ordering::Greater,
                (None, Some(..)) => Ordering::Less,
                (None, None) => Ordering::Equal,
                (Some(..), Some(..)) if style_edition <= StyleEdition::Edition2024 => {
                    a_ident.as_str().cmp(&b_ident.as_str())
                }
                (Some(..), Some(..)) => version_sort(&a_ident.as_str(), &b_ident.as_str()),
            }
        }
        _ => Ordering::Equal,
    }
}

fn wrap_reorderable_items(
    context: &RewriteContext<'_>,
    list_items: &[ListItem],
    shape: Shape,
) -> RewriteResult {
    let fmt = ListFormatting::new(shape, context.config)
        .separator("")
        .align_comments(false);
    write_list(list_items, &fmt)
}

fn rewrite_reorderable_item(
    context: &RewriteContext<'_>,
    item: &ast::Item,
    shape: Shape,
) -> RewriteResult {
    match item.kind {
        ast::ItemKind::ExternCrate(..) => rewrite_extern_crate(context, item, shape),
        ast::ItemKind::Mod(_, ident, _) => rewrite_mod(context, item, ident, shape),
        _ => Err(RewriteError::Unknown),
    }
}

fn arrange_imports(
    context: &RewriteContext<'_>,
    items: &[&ast::Item],
    span: Span,
) -> Vec<Vec<UseTree>> {
    let mut normalized_items: Vec<_> = items
        .iter()
        .filter_map(|item| UseTree::from_ast_with_normalization(context, item))
        .collect();
    let cloned = normalized_items.clone();
    let list_items = itemize_list(
        context.snippet_provider,
        cloned.iter(),
        "\n",
        ";",
        |item| item.span().lo(),
        |item| item.span().hi(),
        |_item| Ok(String::new()),
        span.lo(),
        span.hi(),
        false,
    );
    for (item, list_item) in normalized_items.iter_mut().zip(list_items) {
        item.list_item = Some(list_item.clone());
    }
    normalized_items = normalize_use_trees_with_granularity(
        normalized_items,
        context.config.imports_granularity(),
        context.snippet_provider,
    );

    let mut regrouped_items = match context.config.group_imports() {
        GroupImportsTactic::Preserve | GroupImportsTactic::One => {
            vec![normalized_items]
        }
        GroupImportsTactic::StdExternalCrate => group_imports(normalized_items),
    };

    if context.config.reorder_imports() {
        for items in &mut regrouped_items {
            sort_imports(items);
        }
    }
    regrouped_items
}

fn rewrite_reorderable_or_regroupable_items(
    context: &RewriteContext<'_>,
    reorderable_items: &[&ast::Item],
    shape: Shape,
    span: Span,
) -> RewriteResult {
    if let Some(ast::ItemKind::Use(..)) = reorderable_items.first().map(|item| &item.kind) {
        let regrouped_items = arrange_imports(context, reorderable_items, span);

        let nested_shape = shape.offset_left(4, span)?.sub_width(1, span)?;
        let item_vec: Vec<_> = regrouped_items
            .into_iter()
            .filter(|use_group| !use_group.is_empty())
            .map(|use_group| {
                let item_vec: Vec<_> = use_group
                    .into_iter()
                    .map(|use_tree| {
                        let item = use_tree.rewrite_top_level(context, nested_shape);
                        if let Some(list_item) = use_tree.list_item {
                            ListItem { item, ..list_item }
                        } else {
                            ListItem::from_item(item)
                        }
                    })
                    .collect();
                wrap_reorderable_items(context, &item_vec, nested_shape)
            })
            .collect::<Result<Vec<_>, RewriteError>>()?;

        let join_string = format!("\n\n{}", shape.indent.to_string(context.config));
        Ok(item_vec.join(&join_string))
    } else {
        let list_items = itemize_list(
            context.snippet_provider,
            reorderable_items.iter(),
            "\n",
            ";",
            |item| item.span().lo(),
            |item| item.span().hi(),
            |item| rewrite_reorderable_item(context, item, shape),
            span.lo(),
            span.hi(),
            false,
        );

        let mut item_pair_vec: Vec<_> = list_items.zip(reorderable_items.iter()).collect();
        item_pair_vec.sort_by(|a, b| compare_items(a.1, b.1, context));
        let item_vec: Vec<_> = item_pair_vec.into_iter().map(|pair| pair.0).collect();

        wrap_reorderable_items(context, &item_vec, shape)
    }
}

fn contains_macro_use_attr(item: &ast::Item) -> bool {
    attr::contains_name(&item.attrs, sym::macro_use)
        || item
            .attrs
            .iter()
            .filter_map(ast::Attribute::meta)
            .any(|meta| applies_macro_use(&meta))
}

fn applies_macro_use(meta: &ast::MetaItem) -> bool {
    let ast::MetaItemKind::List(items) = &meta.kind else {
        return false;
    };
    meta.has_name(sym::cfg_attr)
        && items
            .iter()
            .skip(1)
            .filter_map(ast::MetaItemInner::meta_item)
            .any(|item| item.has_name(sym::macro_use) || applies_macro_use(item))
}

fn group_imports(uts: Vec<UseTree>) -> Vec<Vec<UseTree>> {
    let mut std_imports = Vec::new();
    let mut external_imports = Vec::new();
    let mut local_imports = Vec::new();

    for ut in uts {
        match ut.path.first().map(|segment| &segment.kind) {
            Some(UseSegmentKind::Ident(id, _)) => match id.as_ref() {
                "std" | "alloc" | "core" => std_imports.push(ut),
                _ => external_imports.push(ut),
            },
            Some(UseSegmentKind::Slf(_) | UseSegmentKind::Super(_) | UseSegmentKind::Crate(_)) => {
                local_imports.push(ut);
            }
            Some(UseSegmentKind::Glob | UseSegmentKind::List(_)) | None => {
                external_imports.push(ut);
            }
        }
    }

    vec![std_imports, external_imports, local_imports]
}

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
enum ReorderableItemKind {
    ExternCrate,
    Mod,
    Use,
    Other,
}

impl ReorderableItemKind {
    fn from(item: &ast::Item) -> Self {
        match item.kind {
            _ if contains_macro_use_attr(item) | contains_skip(&item.attrs) => {
                ReorderableItemKind::Other
            }
            ast::ItemKind::ExternCrate(..) => ReorderableItemKind::ExternCrate,
            ast::ItemKind::Mod(..) if is_mod_decl(item) => ReorderableItemKind::Mod,
            ast::ItemKind::Use(..) => ReorderableItemKind::Use,
            _ => ReorderableItemKind::Other,
        }
    }

    fn is_same_item_kind(self, item: &ast::Item) -> bool {
        ReorderableItemKind::from(item) == self
    }

    fn is_reorderable(self, config: &Config) -> bool {
        match self {
            ReorderableItemKind::ExternCrate | ReorderableItemKind::Use => config.reorder_imports(),
            ReorderableItemKind::Mod => config.reorder_modules(),
            ReorderableItemKind::Other => false,
        }
    }

    fn is_regroupable(self, config: &Config) -> bool {
        match self {
            ReorderableItemKind::ExternCrate
            | ReorderableItemKind::Mod
            | ReorderableItemKind::Other => false,
            ReorderableItemKind::Use => config.group_imports() != GroupImportsTactic::Preserve,
        }
    }

    fn in_group(self, config: &Config) -> bool {
        match self {
            ReorderableItemKind::ExternCrate | ReorderableItemKind::Mod => true,
            ReorderableItemKind::Use => config.group_imports() == GroupImportsTactic::Preserve,
            ReorderableItemKind::Other => false,
        }
    }
}

fn is_last_moved(context: &RewriteContext<'_>, items: &[&ast::Item]) -> bool {
    let Some(last) = items.len().checked_sub(1).filter(|last| *last > 0) else {
        return false;
    };
    let mut order: Vec<usize> = (0..items.len()).collect();
    if !matches!(
        items.first().map(|item| &item.kind),
        Some(ast::ItemKind::Use(..))
    ) {
        order.sort_by(|a, b| match (items.get(*a), items.get(*b)) {
            (Some(a), Some(b)) => compare_items(a, b, context),
            _ => Ordering::Equal,
        });
        return order.last() != Some(&last);
    }
    let (Some(first), Some(last)) = (items.first(), items.last()) else {
        return false;
    };
    let Some(end) =
        UseTree::from_ast_with_normalization(context, last).map(|tree| tree.span().hi())
    else {
        return true;
    };
    let span = mk_sp(first.span().lo(), last.span().hi());
    let trees: Vec<UseTree> = arrange_imports(context, items, span)
        .into_iter()
        .flatten()
        .collect();
    let is_from_last = |tree: &UseTree| tree.span().hi() == end;
    trees
        .iter()
        .skip_while(|tree| !is_from_last(tree))
        .any(|tree| !is_from_last(tree))
        || !trees.iter().any(is_from_last)
}

fn line_comment_after(text: &str, end: usize) -> usize {
    let line = text
        .get(end..)
        .and_then(|rest| rest.lines().next())
        .unwrap_or_default()
        .trim_end();
    let comment = line.trim_start();
    let is_comment = comment.starts_with("//")
        && !comment.starts_with("//!")
        && (!comment.starts_with("///") || comment.starts_with("////"))
        || comment.starts_with("/*")
            && !comment.starts_with("/*!")
            && (!comment.starts_with("/**") || comment.starts_with("/***"))
            && comment.find("*/") == comment.len().checked_sub(2);
    if is_comment { line.len() } else { 0 }
}

impl FmtVisitor<'_> {
    fn walk_reorderable_or_regroupable_items(
        &mut self,
        items: &[&ast::Item],
        item_kind: ReorderableItemKind,
        in_group: bool,
    ) -> usize {
        let Some(first) = items.first() else {
            return 0;
        };
        let (_, mut last_line) = self.snippet_provider.line_range(first.span());
        let item_length = items
            .iter()
            .take_while(|ppi| {
                item_kind.is_same_item_kind(ppi)
                    && (!in_group || {
                        let (first_line, end_line) = self.snippet_provider.line_range(ppi.span());
                        let in_same_group = first_line < last_line.plus(2);
                        last_line = end_line;
                        in_same_group
                    })
            })
            .count();
        let items = items.cut(..item_length);

        if let [first, .., last] | [first @ last] = items {
            let end = last.span().hi();
            let comment =
                line_comment_after(self.snippet_provider.entire_snippet(), end.to_usize());
            let comment = if comment > 0 && is_last_moved(&self.get_context(), items) {
                comment
            } else {
                0
            };
            let span = mk_sp(
                first.span().lo(),
                BytePos::from_usize(end.to_usize().plus(comment)),
            );
            let rw = rewrite_reorderable_or_regroupable_items(
                &self.get_context(),
                items,
                self.shape(),
                span,
            );
            self.push_rewrite(span, rw.ok());
        }

        item_length
    }

    pub(crate) fn visit_items_with_reordering(&mut self, mut items: &[&ast::Item]) {
        while let [item, rest @ ..] = items {
            let item_kind = ReorderableItemKind::from(item);
            if item_kind.is_reorderable(self.config) || item_kind.is_regroupable(self.config) {
                let visited_items_num = self.walk_reorderable_or_regroupable_items(
                    items,
                    item_kind,
                    item_kind.in_group(self.config),
                );
                items = items.get(visited_items_num..).unwrap_or_default();
            } else {
                self.visit_item(item);
                items = rest;
            }
        }
    }
}
