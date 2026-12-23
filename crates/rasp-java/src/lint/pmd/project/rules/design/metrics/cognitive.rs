use crate::ast::{BinaryOp, Class, ClassKind, Data, Id, UnaryOp};
use crate::lint::pmd::{File, tree};

enum Step {
    Visit(Id),
    Structural,
    Hybrid,
    Nest,
    Unnest,
    Reset,
    Leave,
}

struct State<'f, 's> {
    file: &'f File<'s>,
    steps: Vec<Step>,
    methods: Vec<Id>,
    operator: Option<BinaryOp>,
    nesting: usize,
    complexity: usize,
}

pub(crate) fn cognitive(file: &File<'_>, method: Id) -> usize {
    let around = file
        .ancestors(method)
        .filter(|above| is_method(file, *above));
    let mut state = State {
        file,
        methods: around.collect(),
        steps: vec![Step::Visit(method)],
        operator: None,
        nesting: 0,
        complexity: 0,
    };
    while let Some(step) = state.steps.pop() {
        match step {
            Step::Visit(id) => state.visit(id),
            Step::Structural => {
                state.complexity += 1 + state.nesting;
                state.nesting += 1;
            }
            Step::Hybrid => {
                state.complexity += 1;
                state.nesting += 1;
            }
            Step::Nest => state.nesting += 1,
            Step::Unnest => state.nesting = state.nesting.saturating_sub(1),
            Step::Reset => state.operator = None,
            Step::Leave => {
                _ = state.methods.pop();
            }
        }
    }
    state.complexity
}

fn is_method(file: &File<'_>, id: Id) -> bool {
    tree::method(file, id).is_some_and(|method| !method.constructor)
}

const fn has_class_body(class: &Class<'_>) -> bool {
    tree::is_anonymous(class) || matches!(class.kind, ClassKind::Class | ClassKind::Interface)
}

impl State<'_, '_> {
    fn visit(&mut self, id: Id) {
        let first = self.steps.len();
        self.plan(id);
        if let Some(planned) = self.steps.get_mut(first..) {
            planned.reverse();
        }
    }

    fn plan(&mut self, id: Id) {
        let file = self.file;
        match file.data(id) {
            Data::If {
                condition,
                then,
                otherwise,
            } => self.branch(id, *condition, *then, *otherwise),
            Data::Block { statements, .. } => {
                for run in tree::runs(file, statements) {
                    self.steps.push(Step::Reset);
                    self.steps.extend(run.iter().copied().map(Step::Visit));
                }
            }
            Data::Break { label } | Data::Continue { label } => {
                self.complexity += usize::from(label.is_some());
            }
            Data::Binary {
                op: op @ (BinaryOp::And | BinaryOp::Or),
                ..
            } => {
                self.complexity += usize::from(self.operator != Some(*op));
                self.operator = Some(*op);
                self.children(id);
            }
            Data::Unary {
                op: UnaryOp::Not, ..
            } => {
                self.operator = None;
                self.children(id);
            }
            Data::Method(method) if !method.constructor => {
                self.methods.push(id);
                self.children(id);
                self.steps.push(Step::Leave);
            }
            Data::MethodInvocation { .. } => {
                self.complexity += usize::from(self.is_recursive(id));
                self.children(id);
            }
            Data::For { .. }
            | Data::ForEach { .. }
            | Data::While { .. }
            | Data::DoWhile { .. }
            | Data::Switch { .. }
            | Data::SwitchExpression { .. }
            | Data::Catch { .. }
            | Data::Conditional { .. } => self.nested(id, Step::Structural),
            Data::Lambda { .. } => self.nested(id, Step::Nest),
            Data::Class(class) if has_class_body(class) => self.nested(id, Step::Nest),
            _ => self.children(id),
        }
    }

    fn children(&mut self, id: Id) {
        let steps = &mut self.steps;
        self.file
            .data(id)
            .children(&mut |child| steps.push(Step::Visit(child)));
    }

    fn nested(&mut self, id: Id, enter: Step) {
        self.steps.push(enter);
        self.children(id);
        self.steps.push(Step::Unnest);
    }

    fn branch(&mut self, id: Id, condition: Id, then: Id, otherwise: Option<Id>) {
        let above = self.file.parent(id).map(|above| self.file.data(above));
        let is_first = !matches!(above, Some(Data::If { .. }));
        self.steps.push(Step::Visit(condition));
        if is_first {
            self.steps.push(Step::Structural);
        }
        self.steps.push(Step::Visit(then));
        if is_first {
            self.steps.push(Step::Unnest);
        }
        if let Some(otherwise) = otherwise {
            self.steps.push(Step::Hybrid);
            self.steps.push(Step::Visit(otherwise));
            self.steps.push(Step::Unnest);
        }
    }

    fn is_recursive(&self, call: Id) -> bool {
        let Some((_, name, _)) = tree::called(self.file, call) else {
            return false;
        };
        let mut around = self.methods.iter();
        if !around.any(|id| tree::method(self.file, *id).is_some_and(|own| own.name == name)) {
            return false;
        }
        let types = self.file.types();
        let method = types.method(types.call(call).sig.sym);
        method
            .declaration
            .is_some_and(|declaration| self.methods.contains(&declaration))
    }
}
