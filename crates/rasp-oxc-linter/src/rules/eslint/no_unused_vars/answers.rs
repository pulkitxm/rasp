//! Answers that hold for a whole declaration or file, so that they are found
//! once and not again for each symbol.

use std::cell::{OnceCell, RefCell};

use rustc_hash::{FxHashMap, FxHashSet};

use oxc_semantic::{NodeId, Scoping, SymbolId};

pub(super) struct DeclarationAnswers<'s> {
    scoping: &'s Scoping,
    exported_names: FxHashSet<&'s str>,
    symbols_by_name: OnceCell<FxHashMap<&'s str, Vec<SymbolId>>>,
    unused_imports: RefCell<FxHashMap<NodeId, bool>>,
    last_used_parameters: RefCell<FxHashMap<NodeId, Option<usize>>>,
}

impl<'s> DeclarationAnswers<'s> {
    pub fn new(scoping: &'s Scoping, exported_names: FxHashSet<&'s str>) -> Self {
        Self {
            scoping,
            exported_names,
            symbols_by_name: OnceCell::new(),
            unused_imports: RefCell::default(),
            last_used_parameters: RefCell::default(),
        }
    }

    pub fn exported_names(&self) -> &FxHashSet<&'s str> {
        &self.exported_names
    }

    /// The symbols called `name`, in the order of their ids.
    pub fn symbols_named(&self, name: &str) -> &[SymbolId] {
        self.symbols_by_name
            .get_or_init(|| {
                let mut symbols: FxHashMap<&str, Vec<SymbolId>> = FxHashMap::default();
                for symbol_id in self.scoping.symbol_ids() {
                    symbols.entry(self.scoping.symbol_name(symbol_id)).or_default().push(symbol_id);
                }
                symbols
            })
            .get(name)
            .map_or(&[], Vec::as_slice)
    }

    /// Whether every specifier of the import declaration `import` is unused.
    pub fn all_specifiers_unused(&self, import: NodeId, find: impl FnOnce() -> bool) -> bool {
        if let Some(&all_unused) = self.unused_imports.borrow().get(&import) {
            return all_unused;
        }
        let all_unused = find();
        self.unused_imports.borrow_mut().insert(import, all_unused);
        all_unused
    }

    /// The position of the last parameter of `params` that is used. A used rest
    /// parameter comes after every position.
    pub fn last_used_parameter(
        &self,
        params: NodeId,
        find: impl FnOnce() -> Option<usize>,
    ) -> Option<usize> {
        if let Some(&position) = self.last_used_parameters.borrow().get(&params) {
            return position;
        }
        let position = find();
        self.last_used_parameters.borrow_mut().insert(params, position);
        position
    }
}
