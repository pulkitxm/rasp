use std::num::NonZeroU32;

use super::state::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PieceId(NonZeroU32);

impl PieceId {
    fn new(index: usize) -> Self {
        let raw = u32::try_from(index).unwrap_or(u32::MAX - 1);
        Self(NonZeroU32::MIN.saturating_add(raw))
    }

    pub fn index(self) -> usize {
        self.0.get() as usize - 1
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Slice {
    start: u32,
    len: u32,
}

impl Slice {
    fn new(start: usize, end: usize) -> Self {
        Self {
            start: start as u32,
            len: (end - start) as u32,
        }
    }

    pub fn range(self) -> std::ops::Range<usize> {
        self.start as usize..(self.start + self.len) as usize
    }

    pub fn len(self) -> usize {
        self.len as usize
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Line {
    pub start: u32,
    pub end: u32,
    pub width: u32,
}

#[derive(Clone, Debug)]
pub(super) struct Text {
    pub first: Line,
    pub rest: Box<[Line]>,
}

impl Text {
    fn characters(&self) -> u32 {
        self.first.width + self.rest.iter().map(|line| line.width).sum::<u32>()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Commas {
    AlwaysTrailing,
    Trailing,
    NonTrailing,
    None,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ListStyle {
    pub commas: Commas,
    pub split_cost: u8,
    pub space_when_unsplit: bool,
}

impl ListStyle {
    pub const DEFAULT: Self = Self::commas(Commas::Trailing);
    pub const SPACED: Self = Self {
        space_when_unsplit: true,
        ..Self::DEFAULT
    };

    pub const fn commas(commas: Commas) -> Self {
        Self {
            commas,
            split_cost: 1,
            space_when_unsplit: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TypeBody {
    Block,
    List,
    Semicolon,
}

#[derive(Debug)]
pub(super) struct Code {
    pub text: Text,
    pub soft: bool,
    pub leading_comments: Slice,
    pub hanging_comments: Vec<PieceId>,
}

#[derive(Debug)]
pub(super) struct Comment {
    pub text: Text,
    pub soft: bool,
    pub trailing: Whitespace,
    pub toggle: Option<FormatToggle>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct FormatToggle {
    pub enable: bool,
    pub source_offset: u32,
}

#[derive(Debug)]
pub(super) struct OldAssign {
    pub left: Option<PieceId>,
    pub operator: PieceId,
    pub right: PieceId,
    pub can_block_split_left: bool,
    pub can_block_split_right: bool,
    pub avoid_block_split_right: bool,
}

#[derive(Debug)]
pub(super) struct CaseExpression {
    pub pattern: PieceId,
    pub guard: Option<PieceId>,
    pub arrow: PieceId,
    pub body: PieceId,
    pub can_block_split_pattern: bool,
    pub pattern_is_logical_or: bool,
    pub can_block_split_body: bool,
}

#[derive(Debug)]
pub(super) struct Chain {
    pub target: PieceId,
    pub calls: Slice,
    pub leading_properties: usize,
    pub block_call: Option<usize>,
    pub indent: Indent,
    pub cascade: bool,
    pub allow_split_in_target: bool,
    pub single_element_target: bool,
    pub is_3_7: bool,
}

#[derive(Debug)]
pub(super) struct Constructor {
    pub header: PieceId,
    pub parameters: Option<PieceId>,
    pub redirect: Option<PieceId>,
    pub initializer_separator: Option<PieceId>,
    pub initializers: Option<PieceId>,
    pub body: PieceId,
    pub can_split_parameters: bool,
    pub has_optional_parameter: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Section {
    pub header: PieceId,
    pub statement: PieceId,
    pub is_block: bool,
}

#[derive(Debug)]
pub(super) struct IfCase {
    pub value: PieceId,
    pub pattern: PieceId,
    pub guard: Option<PieceId>,
    pub can_block_split_pattern: bool,
    pub block_format_with_guard: bool,
}

#[derive(Debug)]
pub(super) struct List {
    pub before: Option<PieceId>,
    pub elements: Slice,
    pub after: Option<PieceId>,
    pub style: ListStyle,
    pub last_non_comment: Option<usize>,
    pub block_shaped: bool,
    pub has_block_element: bool,
}

#[derive(Debug)]
pub(super) struct ListElement {
    pub leading_comments: Slice,
    pub content: Option<PieceId>,
    pub hanging_comments: Slice,
    pub comments_before_delimiter: usize,
    pub delimiter: &'static str,
    pub allow_newlines_when_unsplit: bool,
    pub indent_when_block_formatted: bool,
    pub blank_after: bool,
}

#[derive(Debug)]
pub(super) struct SequenceElement {
    pub indent: Indent,
    pub piece: PieceId,
    pub hanging_comments: Slice,
    pub blank_after: bool,
}

#[derive(Debug)]
pub(super) struct PrimaryType {
    pub header: PieceId,
    pub parameters: PieceId,
    pub clauses: Slice,
    pub body: PieceId,
    pub body_type: TypeBody,
}

#[derive(Debug)]
pub(super) struct Variable {
    pub header: PieceId,
    pub variables: Slice,
    pub has_type: bool,
    pub is_3_7: bool,
}

#[derive(Debug)]
pub(super) enum Kind {
    Space,
    Newline,
    Code(Box<Code>),
    Comment(Box<Comment>),
    Adjacent(Slice),
    Assign {
        left: PieceId,
        right: PieceId,
        avoid_split: bool,
    },
    OldAssign(OldAssign),
    CaseExpression(Box<CaseExpression>),
    Chain(Box<Chain>),
    Clause {
        header: PieceId,
        clauses: Slice,
        allow_leading: bool,
    },
    Constructor(Box<Constructor>),
    ControlFlow {
        sections: Vec<Section>,
        is_statement: bool,
    },
    For {
        keyword: PieceId,
        parts: PieceId,
        indent: bool,
    },
    ForIn {
        variable: PieceId,
        sequence: PieceId,
        can_block_split_sequence: bool,
        is_3_7: bool,
    },
    Grouping(PieceId),
    IfCase(IfCase),
    Infix {
        operands: Slice,
        indent: Indent,
        conditional: bool,
        is_3_7: bool,
    },
    LeadingComment {
        comments: Slice,
        piece: PieceId,
    },
    List(Box<List>),
    ListElement(Box<ListElement>),
    Prefix(PieceId),
    Sequence(Slice),
    Block {
        left_bracket: PieceId,
        elements: PieceId,
        right_bracket: PieceId,
    },
    SequenceElement(SequenceElement),
    Type {
        header: PieceId,
        body: PieceId,
        body_type: TypeBody,
    },
    PrimaryType(Box<PrimaryType>),
    TypeParameterBound {
        parameter: PieceId,
        bound: PieceId,
    },
    TypeTest {
        expression: PieceId,
        operator: PieceId,
        ty: PieceId,
        can_block_split: bool,
    },
    Variable(Variable),
}

impl Kind {
    pub fn additional_states(&self) -> &'static [State] {
        match self {
            Self::Assign { .. } => &[ASSIGN_BLOCK_OR_HEADLINE_RIGHT, ASSIGN_BLOCK_LEFT, SPLIT],
            Self::OldAssign(piece) => {
                match (piece.can_block_split_left, piece.can_block_split_right) {
                    (true, true) => &[
                        OLD_ASSIGN_BLOCK_LEFT,
                        OLD_ASSIGN_BLOCK_RIGHT,
                        OLD_ASSIGN_AT_OPERATOR,
                    ],
                    (true, false) => &[OLD_ASSIGN_BLOCK_LEFT, OLD_ASSIGN_AT_OPERATOR],
                    (false, true) => &[OLD_ASSIGN_BLOCK_RIGHT, OLD_ASSIGN_AT_OPERATOR],
                    (false, false) => &[OLD_ASSIGN_AT_OPERATOR],
                }
            }
            Self::CaseExpression(piece) => {
                match (piece.can_block_split_body, piece.guard.is_some()) {
                    (true, true) => &[CASE_BLOCK_BODY, CASE_BEFORE_BODY, CASE_BEFORE_WHEN_AND_BODY],
                    (true, false) => &[CASE_BLOCK_BODY, CASE_BEFORE_BODY],
                    (false, true) => &[CASE_BEFORE_BODY, CASE_BEFORE_WHEN_AND_BODY],
                    (false, false) => &[CASE_BEFORE_BODY],
                }
            }
            Self::Chain(piece) => {
                match (piece.block_call.is_some(), piece.leading_properties > 0) {
                    (true, true) => &[CHAIN_BLOCK_TRAILING_CALL, CHAIN_AFTER_PROPERTIES, SPLIT],
                    (true, false) => &[CHAIN_BLOCK_TRAILING_CALL, SPLIT],
                    (false, true) => &[CHAIN_AFTER_PROPERTIES, SPLIT],
                    (false, false) => &[SPLIT],
                }
            }
            Self::Clause { allow_leading, .. } => {
                if *allow_leading {
                    &[CLAUSE_BETWEEN, SPLIT]
                } else {
                    &[SPLIT]
                }
            }
            Self::Constructor(piece) => {
                match (piece.initializers.is_some(), piece.can_split_parameters) {
                    (true, true) => &[
                        CONSTRUCTOR_BEFORE_INITIALIZERS,
                        CONSTRUCTOR_BETWEEN_INITIALIZERS,
                    ],
                    (true, false) => &[CONSTRUCTOR_BEFORE_INITIALIZERS],
                    _ => &[],
                }
            }
            Self::ControlFlow { .. }
            | Self::ForIn { .. }
            | Self::Infix { .. }
            | Self::List(_)
            | Self::Type {
                body_type: TypeBody::List,
                ..
            } => &[SPLIT],
            Self::IfCase(piece) => {
                if piece.guard.is_some() {
                    &[
                        IF_CASE_BEFORE_WHEN,
                        IF_CASE_BEFORE_CASE,
                        IF_CASE_BEFORE_BOTH,
                    ]
                } else {
                    &[IF_CASE_BEFORE_CASE]
                }
            }
            Self::PrimaryType(piece) => {
                if piece.clauses.len() > 0 {
                    &[
                        TYPE_BEFORE_CLAUSES,
                        TYPE_INLINE_CLAUSES,
                        TYPE_BETWEEN_CLAUSES,
                        SPLIT,
                    ]
                } else {
                    &[TYPE_BETWEEN_CLAUSES, SPLIT]
                }
            }
            Self::TypeParameterBound { .. } => &[BOUND_INSIDE, BOUND_BEFORE_EXTENDS],
            Self::TypeTest {
                can_block_split, ..
            } => {
                if *can_block_split {
                    &[TYPE_TEST_BLOCK_EXPRESSION, SPLIT]
                } else {
                    &[SPLIT]
                }
            }
            Self::Variable(piece) => match (piece.variables.len() > 1, piece.has_type) {
                (true, true) => &[VARIABLE_BETWEEN, VARIABLE_AFTER_TYPE],
                (true, false) => &[VARIABLE_BETWEEN],
                (false, true) => &[VARIABLE_AFTER_TYPE],
                (false, false) => &[],
            },
            _ => &[],
        }
    }

    pub fn state_cost(&self, state: State) -> u32 {
        let cost = match self {
            Self::Assign { avoid_split, .. } if state == SPLIT => u8::from(*avoid_split),
            Self::OldAssign(piece)
                if state == OLD_ASSIGN_BLOCK_RIGHT && piece.avoid_block_split_right =>
            {
                1
            }
            Self::Chain(piece) => piece.state_cost(state),
            Self::List(piece) if state == SPLIT => piece.style.split_cost,
            _ => state.cost,
        };
        u32::from(cost)
    }
}

impl Chain {
    fn state_cost(&self, state: State) -> u8 {
        if !self.is_3_7 {
            if self.single_element_target && (state == CHAIN_AFTER_PROPERTIES || state == SPLIT) {
                return 0;
            }
            if !self.cascade && self.leading_properties == self.calls.len() && state == SPLIT {
                return 2;
            }
        }
        if state == SPLIT && self.cascade {
            0
        } else {
            state.cost
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Meta {
    pub states: &'static [State],
    pub children: Slice,
    pub offspring: Slice,
    pub hard_newline: bool,
    pub characters: u32,
    pub widest_line: Option<u32>,
    pub split_width: Option<u32>,
}

const UNMEASURED: Meta = Meta {
    states: &[],
    children: Slice { start: 0, len: 0 },
    offspring: Slice { start: 0, len: 0 },
    hard_newline: false,
    characters: 0,
    widest_line: None,
    split_width: None,
};

#[derive(Debug, Default)]
pub(super) struct Pieces {
    pub text: String,
    kinds: Vec<Kind>,
    pinned: Vec<Option<State>>,
    ids: Vec<PieceId>,
    metas: Vec<Meta>,
    children: Vec<PieceId>,
    offspring: Vec<PieceId>,
}

impl Pieces {
    pub fn with_capacity(source: usize, tokens: usize) -> Self {
        Self {
            text: String::with_capacity(source),
            kinds: Vec::with_capacity(tokens),
            pinned: Vec::with_capacity(tokens),
            ids: Vec::with_capacity(tokens),
            ..Self::default()
        }
    }

    pub fn add(&mut self, kind: Kind) -> PieceId {
        self.kinds.push(kind);
        self.pinned.push(None);
        PieceId::new(self.kinds.len() - 1)
    }

    pub fn slice(&mut self, ids: &[PieceId]) -> Slice {
        let start = self.ids.len();
        self.ids.extend_from_slice(ids);
        Slice::new(start, self.ids.len())
    }

    pub fn len(&self) -> usize {
        self.kinds.len()
    }

    pub fn kind(&self, id: PieceId) -> &Kind {
        &self.kinds[id.index()]
    }

    pub fn kind_mut(&mut self, id: PieceId) -> &mut Kind {
        &mut self.kinds[id.index()]
    }

    pub fn list(&self, slice: Slice) -> &[PieceId] {
        &self.ids[slice.range()]
    }

    pub fn meta(&self, id: PieceId) -> &Meta {
        &self.metas[id.index()]
    }

    pub fn children(&self, id: PieceId) -> &[PieceId] {
        &self.children[self.meta(id).children.range()]
    }

    pub fn offspring(&self, id: PieceId) -> &[PieceId] {
        &self.offspring[self.meta(id).offspring.range()]
    }

    pub fn is_stateful(&self, id: PieceId) -> bool {
        !self.meta(id).states.is_empty()
    }

    pub fn pinned(&self, id: PieceId) -> Option<State> {
        self.pinned[id.index()]
    }

    pub fn has_block_element(&self, id: PieceId) -> bool {
        matches!(self.kind(id), Kind::List(list) if list.has_block_element)
    }

    pub fn pin(&mut self, id: PieceId, state: State) {
        let pinned = &mut self.pinned[id.index()];
        if pinned.is_some() {
            return;
        }
        *pinned = Some(state);
        let mut constraints = Vec::new();
        self.constraints(id, state, &mut |piece, state| {
            constraints.push((piece, state))
        });
        for (piece, state) in constraints {
            self.pin(piece, state);
        }
    }

    pub fn prevent_splits(&mut self, id: PieceId) {
        if !matches!(self.kind(id), Kind::ListElement(_)) {
            self.pin(id, UNSPLIT);
        }
        let mut children = Vec::new();
        self.for_each_child(id, &mut |child| children.push(child));
        for child in children {
            self.prevent_splits(child);
        }
    }

    pub fn constraints(&self, id: PieceId, state: State, f: &mut dyn FnMut(PieceId, State)) {
        match self.kind(id) {
            Kind::OldAssign(piece) if state == OLD_ASSIGN_BLOCK_LEFT => {
                if let Some(left) = piece.left {
                    f(left, SPLIT);
                }
            }
            Kind::Constructor(piece) => {
                if let (Some(parameters), Some(initializers)) =
                    (piece.parameters, piece.initializers)
                {
                    let (first, second) = match state {
                        UNSPLIT => (UNSPLIT, UNSPLIT),
                        CONSTRUCTOR_BEFORE_INITIALIZERS => (UNSPLIT, SPLIT),
                        CONSTRUCTOR_BETWEEN_INITIALIZERS => (SPLIT, SPLIT),
                        _ => return,
                    };
                    f(parameters, first);
                    f(initializers, second);
                }
            }
            Kind::ControlFlow {
                sections,
                is_statement: false,
            } => {
                for section in sections.iter().filter(|section| section.is_block) {
                    f(section.statement, state);
                }
            }
            Kind::List(list) if list.style.commas == Commas::Trailing => {
                if let Some(last) = list.last_non_comment {
                    let comma = if state == SPLIT {
                        LIST_ELEMENT_COMMA
                    } else {
                        UNSPLIT
                    };
                    f(self.list(list.elements)[last], comma);
                }
            }
            Kind::Type { body, .. } if state == SPLIT => f(*body, SPLIT),
            _ => {}
        }
    }

    fn for_each_child(&self, id: PieceId, f: &mut dyn FnMut(PieceId)) {
        let mut all = |slice: Slice| self.list(slice).iter().copied().for_each(&mut *f);
        match self.kind(id) {
            Kind::Space | Kind::Newline | Kind::Comment(_) => {}
            Kind::Code(piece) => {
                all(piece.leading_comments);
                piece.hanging_comments.iter().copied().for_each(f);
            }
            Kind::Adjacent(pieces) | Kind::Sequence(pieces) => all(*pieces),
            Kind::Infix { operands, .. } => all(*operands),
            Kind::Assign { left, right, .. } => {
                f(*left);
                f(*right);
            }
            Kind::OldAssign(piece) => {
                piece.left.into_iter().for_each(&mut *f);
                f(piece.operator);
                f(piece.right);
            }
            Kind::CaseExpression(piece) => {
                f(piece.pattern);
                piece.guard.into_iter().for_each(&mut *f);
                f(piece.arrow);
                f(piece.body);
            }
            Kind::Chain(piece) => {
                f(piece.target);
                self.list(piece.calls).iter().copied().for_each(f);
            }
            Kind::Clause {
                header, clauses, ..
            } => {
                f(*header);
                self.list(*clauses).iter().copied().for_each(f);
            }
            Kind::Constructor(piece) => {
                f(piece.header);
                [
                    piece.redirect,
                    piece.redirect,
                    piece.initializer_separator,
                    piece.initializers,
                ]
                .into_iter()
                .flatten()
                .for_each(&mut *f);
                f(piece.body);
            }
            Kind::ControlFlow { sections, .. } => {
                for section in sections {
                    f(section.header);
                    f(section.statement);
                }
            }
            Kind::For { keyword, parts, .. } => {
                f(*keyword);
                f(*parts);
            }
            Kind::ForIn {
                variable, sequence, ..
            } => {
                f(*variable);
                f(*sequence);
            }
            Kind::Grouping(content) | Kind::Prefix(content) => f(*content),
            Kind::IfCase(piece) => {
                f(piece.value);
                f(piece.pattern);
                piece.guard.into_iter().for_each(f);
            }
            Kind::LeadingComment { comments, piece } => {
                all(*comments);
                f(*piece);
            }
            Kind::List(piece) => {
                piece.before.into_iter().for_each(&mut *f);
                self.list(piece.elements).iter().copied().for_each(&mut *f);
                piece.after.into_iter().for_each(f);
            }
            Kind::ListElement(piece) => {
                all(piece.leading_comments);
                piece.content.into_iter().for_each(&mut *f);
                self.list(piece.hanging_comments)
                    .iter()
                    .copied()
                    .for_each(f);
            }
            Kind::Block {
                left_bracket,
                elements,
                right_bracket,
            } => {
                f(*left_bracket);
                f(*elements);
                f(*right_bracket);
            }
            Kind::SequenceElement(piece) => {
                f(piece.piece);
                self.list(piece.hanging_comments)
                    .iter()
                    .copied()
                    .for_each(f);
            }
            Kind::Type { header, body, .. } => {
                f(*header);
                f(*body);
            }
            Kind::PrimaryType(piece) => {
                f(piece.header);
                f(piece.parameters);
                self.list(piece.clauses).iter().copied().for_each(&mut *f);
                f(piece.body);
            }
            Kind::TypeParameterBound { parameter, bound } => {
                f(*parameter);
                f(*bound);
            }
            Kind::TypeTest {
                expression,
                operator,
                ty,
                ..
            } => {
                f(*expression);
                f(*operator);
                f(*ty);
            }
            Kind::Variable(piece) => {
                f(piece.header);
                self.list(piece.variables).iter().copied().for_each(f);
            }
        }
    }

    pub fn measure(&mut self, root: PieceId) {
        self.metas = vec![UNMEASURED; self.kinds.len()];
        self.children.reserve(self.kinds.len());
        let mut roots = vec![root];
        while let Some(root) = roots.pop() {
            self.measure_piece(root, &mut roots);
        }
    }

    fn measure_piece(&mut self, id: PieceId, roots: &mut Vec<PieceId>) {
        let states = self.kind(id).additional_states();
        let offspring_start = self.offspring.len();
        if !states.is_empty() {
            self.offspring.push(id);
        }
        let start = self.children.len();
        let mut children = std::mem::take(&mut self.children);
        self.for_each_child(id, &mut |child| children.push(child));
        self.children = children;
        let end = self.children.len();
        if let Kind::Constructor(piece) = self.kind(id) {
            roots.extend(piece.parameters);
        }
        let mut hard_newline = false;
        let mut characters = 0u32;
        for index in start..end {
            let child = self.children[index];
            self.measure_piece(child, roots);
            let meta = self.meta(child);
            hard_newline |= meta.hard_newline;
            characters = characters.saturating_add(meta.characters);
        }
        let kind = self.kind(id);
        match kind {
            Kind::Space => characters = 1,
            Kind::Newline => hard_newline = true,
            Kind::Code(piece) => {
                hard_newline = !piece.text.rest.is_empty();
                characters = if piece.soft {
                    0
                } else {
                    piece.text.characters()
                };
            }
            Kind::Comment(piece) => {
                hard_newline = piece.trailing.has_newline() || !piece.text.rest.is_empty();
                characters = if piece.soft {
                    0
                } else {
                    piece.text.characters()
                };
            }
            Kind::Sequence(elements) => hard_newline = elements.len() > 1,
            Kind::Block { .. } => hard_newline = true,
            _ => {}
        }
        let split_width = self.split_width(id);
        let widest_line = self.widest_line(id, Slice::new(start, end), hard_newline);
        self.metas[id.index()] = Meta {
            states,
            children: Slice::new(start, end),
            offspring: Slice::new(offspring_start, self.offspring.len()),
            hard_newline,
            characters,
            widest_line,
            split_width,
        };
    }

    fn widest_line(&self, id: PieceId, children: Slice, hard_newline: bool) -> Option<u32> {
        if hard_newline || !matches!(self.pinned(id), None | Some(UNSPLIT)) {
            return None;
        }
        let (own, between) = match self.kind(id) {
            Kind::Constructor(_) | Kind::LeadingComment { .. } => return None,
            Kind::Comment(piece) if piece.toggle.is_some() => return None,
            Kind::Code(piece) if !piece.leading_comments.range().is_empty() => return None,
            Kind::Comment(piece) => (piece.text.characters() + 1, 1),
            Kind::Code(piece) => (piece.text.characters(), 1),
            Kind::Space => (1, 0),
            Kind::ListElement(piece) => (2 + piece.delimiter.len() as u32, 1),
            Kind::Adjacent(_) | Kind::Grouping(_) | Kind::Prefix(_) => (0, 0),
            _ => (0, 1),
        };
        self.children[children.range()]
            .iter()
            .try_fold(own, |total, &child| {
                Some(
                    total
                        .saturating_add(self.meta(child).widest_line?)
                        .saturating_add(between),
                )
            })
    }

    pub fn fits(&self, id: PieceId, width: u32) -> bool {
        self.meta(id)
            .widest_line
            .is_some_and(|widest| widest <= width)
    }

    fn split_width(&self, id: PieceId) -> Option<u32> {
        match self.kind(id) {
            Kind::Infix { operands, .. } => {
                Some(self.list(*operands).iter().fold(0u32, |total, &operand| {
                    let meta = self.meta(operand);
                    if meta.hard_newline {
                        u32::MAX
                    } else {
                        total.saturating_add(meta.characters)
                    }
                }))
            }
            Kind::OldAssign(piece) => self.old_assign_split_width(piece),
            Kind::List(list) => self.list_split_width(list),
            _ => None,
        }
    }

    fn old_assign_split_width(&self, piece: &OldAssign) -> Option<u32> {
        if piece.can_block_split_left || piece.can_block_split_right {
            return None;
        }
        let left = piece.left.map(|left| self.meta(left));
        if left.is_some_and(|left| left.characters == 1) {
            return None;
        }
        let right = self.meta(piece.right);
        if right.hard_newline || left.is_some_and(|left| left.hard_newline) {
            return Some(u32::MAX);
        }
        Some(
            left.map_or(0, |left| left.characters)
                .saturating_add(self.meta(piece.operator).characters)
                .saturating_add(right.characters),
        )
    }

    fn list_split_width(&self, list: &List) -> Option<u32> {
        let mut surrounding = 0u32;
        if let Some(before) = list.before {
            let before = self.meta(before);
            if before.hard_newline {
                return Some(u32::MAX);
            }
            surrounding = surrounding.saturating_add(before.characters);
        }
        if let Some(after) = list.after {
            surrounding = surrounding.saturating_add(self.meta(after).characters);
        }
        let mut current = surrounding;
        let mut longest = None;
        for &element in self.list(list.elements) {
            if self.allows_newlines(element) {
                current = surrounding;
                continue;
            }
            let meta = self.meta(element);
            if meta.hard_newline {
                return Some(u32::MAX);
            }
            current = current.saturating_add(meta.characters);
            if longest.is_some() {
                current = current.saturating_add(2);
            }
            longest = longest.max(Some(current));
        }
        longest
    }

    fn allows_newlines(&self, id: PieceId) -> bool {
        matches!(self.kind(id), Kind::ListElement(element) if element.allow_newlines_when_unsplit)
    }

    pub fn fixed_state(&self, id: PieceId, page_width: i64) -> Option<State> {
        if i64::from(self.meta(id).split_width?) <= page_width {
            return None;
        }
        Some(match self.kind(id) {
            Kind::OldAssign(_) => OLD_ASSIGN_AT_OPERATOR,
            _ => SPLIT,
        })
    }

    pub fn pin_by_page_width(&mut self, id: PieceId, page_width: i64) {
        if let Some(state) = self.fixed_state(id, page_width) {
            self.pin(id, state);
        }
        for index in self.meta(id).children.range() {
            self.pin_by_page_width(self.children[index], page_width);
        }
    }

    pub fn allowed_shapes(&self, parent: PieceId, state: State, child: PieceId) -> Shapes {
        match self.kind(parent) {
            Kind::Assign { left, right, .. } => match state {
                UNSPLIT => Shapes::INLINE,
                ASSIGN_BLOCK_LEFT if child == *left => Shapes::BLOCK,
                ASSIGN_BLOCK_LEFT if child == *right => Shapes::INLINE_OR_OTHER,
                ASSIGN_BLOCK_OR_HEADLINE_RIGHT if child == *right => Shapes::BLOCK_OR_HEADLINE,
                _ => Shapes::ALL,
            },
            Kind::OldAssign(_) => Shapes::any_if(state != UNSPLIT),
            Kind::ControlFlow { .. } | Kind::Infix { .. } => Shapes::any_if(state == SPLIT),
            Kind::CaseExpression(piece) => piece.allowed_shapes(state, child),
            Kind::Chain(piece) => {
                let calls = self.list(piece.calls);
                if piece.is_3_7 {
                    piece.allowed_shapes_3_7(calls, state, child)
                } else {
                    piece.allowed_shapes(calls, state, child)
                }
            }
            Kind::Clause {
                header,
                clauses,
                allow_leading,
            } => {
                let is_leading = *allow_leading && self.list(*clauses).first() == Some(&child);
                Shapes::any_if(if child == *header || is_leading {
                    state == SPLIT
                } else {
                    state != UNSPLIT
                })
            }
            Kind::Constructor(piece) => Shapes::any_if(
                child == piece.body || piece.initializers.is_none() || state != UNSPLIT,
            ),
            Kind::ForIn {
                sequence,
                can_block_split_sequence,
                is_3_7,
                ..
            } => {
                if state == SPLIT {
                    Shapes::ALL
                } else if *is_3_7 {
                    Shapes::any_if(child == *sequence && *can_block_split_sequence)
                } else if child == *sequence {
                    Shapes::INLINE_OR_BLOCK
                } else {
                    Shapes::INLINE
                }
            }
            Kind::IfCase(piece) => piece.allowed_shapes(state, child),
            Kind::List(list) => {
                if state == SPLIT || list.before == Some(child) || list.after == Some(child) {
                    return Shapes::ALL;
                }
                Shapes::any_if(self.allows_newlines(child))
            }
            Kind::Type {
                body, body_type, ..
            } => Shapes::any_if(child == *body || *body_type != TypeBody::List || state == SPLIT),
            Kind::PrimaryType(piece) => self.primary_type_shapes(piece, state, child),
            Kind::TypeParameterBound { bound, .. } => match state {
                UNSPLIT => Shapes::INLINE,
                BOUND_INSIDE => Shapes::any_if(child == *bound),
                _ => Shapes::ALL,
            },
            Kind::TypeTest { expression, .. } => match state {
                UNSPLIT => Shapes::INLINE,
                TYPE_TEST_BLOCK_EXPRESSION if child == *expression => Shapes::BLOCK,
                _ => Shapes::ALL,
            },
            Kind::Variable(piece) => {
                let single = piece.variables.len() == 1;
                if !piece.is_3_7 && single && !piece.has_type {
                    return Shapes::ALL;
                }
                Shapes::any_if(state != UNSPLIT || child != piece.header && single)
            }
            _ => Shapes::ALL,
        }
    }

    fn primary_type_shapes(&self, piece: &PrimaryType, state: State, child: PieceId) -> Shapes {
        if child == piece.header {
            return Shapes::ALL;
        }
        let is_parameters = child == piece.parameters;
        match state {
            UNSPLIT if child != piece.body => Shapes::INLINE,
            TYPE_BEFORE_CLAUSES if is_parameters => Shapes::INLINE,
            TYPE_INLINE_CLAUSES | TYPE_BETWEEN_CLAUSES if is_parameters => Shapes::BLOCK,
            TYPE_INLINE_CLAUSES if self.list(piece.clauses).contains(&child) => Shapes::INLINE,
            _ => Shapes::ALL,
        }
    }

    pub fn append_text(&mut self, id: PieceId, addition: &str) {
        let end = self.text.len() as u32;
        let width = utf16_width(addition);
        let Kind::Code(code) = &mut self.kinds[id.index()] else {
            return;
        };
        let line = &mut code.text.first;
        if line.end != end {
            let start = line.start as usize;
            line.start = end;
            let copied = line.end as usize;
            self.text.extend_from_within(start..copied);
        }
        self.text.push_str(addition);
        line.end = self.text.len() as u32;
        line.width += width;
    }

    fn line(&mut self, text: &str) -> Line {
        let start = self.text.len() as u32;
        self.text.push_str(text);
        Line {
            start,
            end: self.text.len() as u32,
            width: utf16_width(text),
        }
    }

    pub fn single_line(&mut self, text: &str) -> Text {
        Text {
            first: self.line(text),
            rest: Box::default(),
        }
    }

    pub fn multiple_lines(&mut self, text: &str) -> Text {
        let mut lines = Vec::new();
        let mut rest = text;
        while let Some(at) = rest.find(['\r', '\n']) {
            let line = self.line(&rest[..at]);
            lines.push(line);
            let ending = if rest[at..].starts_with("\r\n") { 2 } else { 1 };
            rest = &rest[at + ending..];
        }
        let last = self.line(rest);
        if lines.is_empty() {
            return Text {
                first: last,
                rest: Box::default(),
            };
        }
        lines.push(last);
        let first = lines.remove(0);
        Text {
            first,
            rest: lines.into_boxed_slice(),
        }
    }
}

fn utf16_width(text: &str) -> u32 {
    if text.is_ascii() {
        text.len() as u32
    } else {
        text.chars().map(|c| c.len_utf16() as u32).sum()
    }
}

impl CaseExpression {
    fn allowed_shapes(&self, state: State, child: PieceId) -> Shapes {
        if child == self.pattern && self.pattern_is_logical_or || child == self.arrow {
            return Shapes::ALL;
        }
        match state {
            CASE_BLOCK_BODY if child == self.body => Shapes::BLOCK,
            CASE_BEFORE_BODY if child == self.pattern => Shapes::any_if(self.guard.is_none()),
            CASE_BEFORE_BODY if child == self.body => Shapes::ALL,
            CASE_BEFORE_WHEN_AND_BODY => Shapes::ALL,
            _ => Shapes::INLINE,
        }
    }
}

impl IfCase {
    fn allowed_shapes(&self, state: State, child: PieceId) -> Shapes {
        let is_guard = self.guard == Some(child);
        if self.block_format_with_guard {
            return match state {
                UNSPLIT if child == self.pattern => Shapes::any_if(self.can_block_split_pattern),
                IF_CASE_BEFORE_WHEN if is_guard => Shapes::ALL,
                IF_CASE_BEFORE_CASE if !is_guard => Shapes::ALL,
                IF_CASE_BEFORE_BOTH => Shapes::ALL,
                _ => Shapes::INLINE,
            };
        }
        let is_only_pattern = child == self.pattern && self.guard.is_none();
        match state {
            UNSPLIT if is_only_pattern && self.can_block_split_pattern => Shapes::INLINE_OR_BLOCK,
            IF_CASE_BEFORE_WHEN if is_guard => Shapes::ALL,
            IF_CASE_BEFORE_CASE if is_only_pattern || child == self.value => Shapes::ALL,
            IF_CASE_BEFORE_BOTH => Shapes::ALL,
            _ => Shapes::INLINE,
        }
    }
}

impl Chain {
    fn call_shapes(&self, calls: &[PieceId], state: State, child: PieceId) -> Shapes {
        match state {
            UNSPLIT => Shapes::INLINE,
            CHAIN_AFTER_PROPERTIES => {
                Shapes::any_if(!calls[..self.leading_properties].contains(&child))
            }
            CHAIN_BLOCK_TRAILING_CALL => {
                Shapes::any_if(self.block_call.is_some_and(|index| calls[index] == child))
            }
            _ => Shapes::ALL,
        }
    }

    fn allowed_shapes(&self, calls: &[PieceId], state: State, child: PieceId) -> Shapes {
        if child != self.target {
            self.call_shapes(calls, state, child)
        } else if state == SPLIT {
            Shapes::ALL
        } else {
            Shapes::INLINE_OR_BLOCK
        }
    }

    fn allowed_shapes_3_7(&self, calls: &[PieceId], state: State, child: PieceId) -> Shapes {
        if child == self.target {
            Shapes::any_if(self.allow_split_in_target || state == SPLIT)
        } else {
            self.call_shapes(calls, state, child)
        }
    }
}
