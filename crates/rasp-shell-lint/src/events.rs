use std::borrow::Cow;
use std::collections::BTreeMap;

use rasp_shell::Token;
use rasp_shell::ast::{ArithmExpr, Command, Loop, ParamExp, ParamPrefix, TestExpr, WordPart};

use crate::commands::{Arg, Call};
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role, Tree};
use crate::words;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    Unknown,
    Kept,
    Number,
    Name,
    Nothing,
    Word(Id),
    Items(Id),
    Array(Option<Id>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Read,
    ReadLength,
    ReadIfSet,
    Write { value: Value, append: bool },
    Element { value: Value },
    Declare,
    Unset,
}

impl Action {
    #[must_use]
    pub const fn writes(self) -> bool {
        matches!(self, Self::Write { .. } | Self::Element { .. })
    }

    #[must_use]
    pub const fn reads(self) -> bool {
        matches!(self, Self::Read | Self::ReadLength | Self::ReadIfSet)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent attribute of a variable"
)]
pub struct Attributes {
    pub local: bool,
    pub exported: bool,
    pub readonly: bool,
    pub integer: bool,
    pub array: bool,
    pub table: bool,
    pub nameref: bool,
    pub function: bool,
    pub global: bool,
}

#[derive(Debug, Clone)]
pub struct Event<'a> {
    pub name: Cow<'a, str>,
    pub action: Action,
    pub id: Id,
    pub span: (usize, usize),
    pub command: Option<Id>,
    pub scope: usize,
    pub attributes: Attributes,
    pub prefix: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeKind {
    Script,
    Function,
    Parentheses,
    Pipeline,
    CommandSubst,
    ProcessSubst,
    Background,
    Coprocess,
    BatsTest,
}

#[derive(Debug, Clone, Copy)]
pub struct Scope {
    pub kind: ScopeKind,
    pub id: Id,
    pub parent: Option<usize>,
}

impl Scope {
    #[must_use]
    pub const fn is_subshell(&self) -> bool {
        !matches!(self.kind, ScopeKind::Script | ScopeKind::Function)
    }
}

#[derive(Debug, Default)]
pub struct Events<'a> {
    pub all: Vec<Event<'a>>,
    pub scopes: Vec<Scope>,
    pub functions: BTreeMap<&'a str, Vec<Id>>,
}

impl<'a> Events<'a> {
    pub(crate) fn of(script: &Script<'a>) -> Self {
        let mut events = Self::default();
        events.scopes.push(Scope {
            kind: ScopeKind::Script,
            id: Id::ROOT,
            parent: None,
        });
        Collector {
            script,
            events: &mut events,
            scope: 0,
        }
        .visit(Id::ROOT);
        events
    }

    pub fn own<'s>(&'s self, script: &'s Script<'a>) -> impl Iterator<Item = &'s Event<'a>> {
        self.all
            .iter()
            .filter(|event| script.tree.file_of(event.id) == 0)
    }

    pub fn scopes_of(&self, scope: usize) -> impl Iterator<Item = &Scope> {
        std::iter::successors(self.scopes.get(scope), |scope| {
            scope.parent.and_then(|parent| self.scopes.get(parent))
        })
    }

    #[must_use]
    pub fn is_function(&self, name: &str) -> bool {
        self.functions.contains_key(name)
    }
}

struct Collector<'s, 'e, 'a> {
    script: &'s Script<'a>,
    events: &'e mut Events<'a>,
    scope: usize,
}

impl Collector<'_, '_, '_> {
    fn visit(&mut self, id: Id) {
        let tree = &self.script.tree;
        let outer = self.scope;
        if let Some(kind) = scope_kind(tree, id) {
            self.scope = self.events.scopes.len();
            self.events.scopes.push(Scope {
                kind,
                id,
                parent: Some(outer),
            });
        }
        if let Some(Node::Command(Command::Func(func))) = tree.node(id)
            && let Some(body) = tree.children(id).next()
        {
            for name in &func.names {
                let bodies = self.events.functions.entry(words::name(name)).or_default();
                bodies.push(body);
            }
        }
        for (when, effect) in [(true, true), (false, false)] {
            for access in effects(self.script, id) {
                if access.first == when {
                    self.events.all.push(Event {
                        scope: self.scope,
                        ..access.event
                    });
                }
            }
            if effect {
                let mut children: Vec<Id> = tree.children(id).collect();
                children.sort_by_key(|child| tree.role(*child) != Role::Redirect);
                for child in children {
                    self.visit(child);
                }
            }
        }
        if let Some(call) = self.script.call(id)
            && let Some(file) = self.script.sourced_by(call)
            && self.script.tree.file_of(file) > self.script.tree.file_of(id)
        {
            self.visit(file);
        }
        self.scope = outer;
    }
}

#[must_use]
pub fn scope_kind(tree: &Tree<'_>, id: Id) -> Option<ScopeKind> {
    match (tree.node(id)?, tree.role(id)) {
        (_, Role::FunctionBody) => Some(ScopeKind::Function),
        (_, Role::BatsBody) => Some(ScopeKind::BatsTest),
        (_, Role::Coprocess) => Some(ScopeKind::Coprocess),
        (Node::Stmt(stmt), _) if stmt.background => Some(ScopeKind::Background),
        (Node::Stmt(_), Role::Left | Role::Right) => {
            let command = tree.parent(id)?;
            matches!(tree.node(command), Some(Node::Command(Command::Binary(binary)))
                if matches!(binary.op, Token::Or | Token::OrAnd))
            .then_some(ScopeKind::Pipeline)
        }
        (Node::Command(Command::Subshell(_)), _) => Some(ScopeKind::Parentheses),
        (Node::Part(WordPart::Cmd(_)), _) => Some(ScopeKind::CommandSubst),
        (Node::Part(WordPart::Proc(_)), _) => Some(ScopeKind::ProcessSubst),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Effect<'a> {
    pub(crate) first: bool,
    pub(crate) event: Event<'a>,
}

struct Effects<'s, 'a> {
    script: &'s Script<'a>,
    found: Vec<Effect<'a>>,
}

pub(crate) fn effects<'a>(script: &Script<'a>, id: Id) -> Vec<Effect<'a>> {
    let mut effects = Effects {
        script,
        found: Vec::new(),
    };
    match script.tree.node(id) {
        Some(Node::Part(WordPart::Param(param))) => effects.param(id, param),
        Some(Node::Part(WordPart::Glob(glob))) => {
            for name in words::mentioned(&glob.pattern.value) {
                effects.add(id, name, Action::Read);
            }
        }
        Some(Node::Assign(_)) => effects.assign(id),
        Some(Node::Arithm(expr)) => effects.arith(id, expr),
        Some(Node::Command(command)) => effects.command(id, command),
        Some(Node::Redirect(redirect)) => {
            if let Some(fd) = &redirect.fd
                && let Some(name) = words::name(fd)
                    .strip_prefix('{')
                    .and_then(|name| name.strip_suffix('}'))
            {
                if words::literal(&redirect.word).as_deref() == Some("-") {
                    effects.add(id, name, Action::Read);
                } else {
                    effects.write(id, name, Value::Number);
                }
            }
        }
        Some(Node::Test(TestExpr::Unary(test))) if test.op == Token::TsVarSet => {
            if let TestExpr::Word(word) = &test.x
                && let Some(name) = words::literal(word)
            {
                let name = name.split('[').next().unwrap_or_default().to_owned();
                effects.add(id, name, Action::ReadIfSet);
            }
        }
        Some(Node::Test(TestExpr::Binary(test))) if compares_numbers(test.op) => {
            for side in script.tree.children(id) {
                if let Some(word) = script.tree.children(side).next()
                    && let Some(name) = script.word_of(word).and_then(words::literal)
                    && words::is_name(&name)
                {
                    effects.add(word, name.into_owned(), Action::Read);
                }
            }
        }
        _ => {}
    }
    effects.found
}

const fn compares_numbers(op: Token) -> bool {
    matches!(
        op,
        Token::TsEql | Token::TsNeq | Token::TsLeq | Token::TsGeq | Token::TsLss | Token::TsGtr
    )
}

const EXPANDED_LATER: &[&str] = &["PROMPT_COMMAND", "PS1", "PS2", "PS3", "PS4"];

impl<'a> Effects<'_, 'a> {
    fn add(&mut self, id: Id, name: impl Into<Cow<'a, str>>, action: Action) {
        let span = self.script.span(id);
        self.push(id, span, name.into(), action, Attributes::default());
    }

    fn push(
        &mut self,
        id: Id,
        span: (usize, usize),
        name: Cow<'a, str>,
        action: Action,
        attributes: Attributes,
    ) {
        self.found.push(Effect {
            first: false,
            event: Event {
                name,
                action,
                id,
                span,
                command: None,
                scope: 0,
                attributes,
                prefix: false,
            },
        });
    }

    fn write(&mut self, id: Id, name: impl Into<Cow<'a, str>>, value: Value) {
        self.add(
            id,
            name,
            Action::Write {
                value,
                append: false,
            },
        );
    }

    fn read_later(&mut self, id: Id, span: (usize, usize), word: Option<Id>) {
        let Some(word) = word.and_then(|word| self.script.word_of(word)) else {
            return;
        };
        let text = words::with_holes(word, ' ');
        for name in words::mentioned(&text) {
            let name = Cow::Owned(name.to_owned());
            self.push(id, span, name, Action::Read, Attributes::default());
            if let Some(effect) = self.found.last_mut() {
                effect.first = true;
            }
        }
    }

    fn param(&mut self, id: Id, param: &'a ParamExp) {
        let is_foreign = matches!(param.prefix, ParamPrefix::IsSet | ParamPrefix::Width);
        if param.flags.is_some() || is_foreign {
            return;
        }
        let Some(name) = words::param_name(param) else {
            return;
        };
        if param.names.is_some() {
            return;
        }
        let op = param.exp.as_ref().map(|expansion| expansion.op);
        let action = match (param.prefix, op) {
            (ParamPrefix::Length, _) => Action::ReadLength,
            (
                _,
                Some(
                    Token::Plus
                    | Token::ColPlus
                    | Token::Minus
                    | Token::ColMinus
                    | Token::Quest
                    | Token::ColQuest
                    | Token::Assgn
                    | Token::ColAssgn,
                ),
            ) => Action::ReadIfSet,
            _ => Action::Read,
        };
        self.add(id, name, action);
        if let Some(effect) = self.found.last_mut() {
            effect.first = true;
        }
        if matches!(op, Some(Token::Assgn | Token::ColAssgn)) {
            self.write(id, name, Value::Kept);
        }
    }

    fn assign(&mut self, id: Id) {
        let tree = &self.script.tree;
        let role = tree.role(id);
        if matches!(role, Role::DeclArg(_)) {
            return;
        }
        let Some(parent) = tree.parent(id) else {
            return;
        };
        self.written(id, Attributes::default());
        if let Some(effect) = self.found.last_mut() {
            effect.event.command = Some(parent);
            effect.event.prefix = self.script.call(parent).is_some();
        }
    }

    fn written(&mut self, id: Id, attributes: Attributes) {
        let tree = &self.script.tree;
        let Some(Node::Assign(assign)) = tree.node(id) else {
            return;
        };
        let Some(lit) = &assign.name else {
            return;
        };
        let name = words::name(lit);
        let child = |role: Role| tree.children(id).find(|id| tree.role(*id) == role);
        let end = child(Role::Index)
            .and_then(|index| self.after(index, "]"))
            .map_or_else(|| crate::tree::offset(lit.end), |(_, end)| end);
        let span = (crate::tree::offset(lit.pos), end);
        if EXPANDED_LATER.contains(&name) {
            self.read_later(id, span, child(Role::Value));
        }
        let value = if assign.array.is_some() {
            Value::Array(child(Role::Array))
        } else {
            child(Role::Value).map_or(Value::Nothing, Value::Word)
        };
        let action = if assign.naked {
            Action::Declare
        } else if assign.index.is_some() {
            Action::Element { value }
        } else {
            Action::Write {
                value,
                append: assign.append,
            }
        };
        self.push(id, span, Cow::Borrowed(name), action, attributes);
    }

    fn arith(&mut self, id: Id, expr: &'a ArithmExpr) {
        match expr {
            ArithmExpr::Word(word) => {
                if self.is_written_only(id) {
                    return;
                }
                if let Some(name) = variable(word) {
                    self.add(id, name, Action::Read);
                    if let Some(effect) = self.found.last_mut() {
                        effect.first = true;
                    }
                }
            }
            ArithmExpr::Binary(binary) if is_assignment(binary.op) => {
                self.arith_write(id, &binary.x, |effects, target| {
                    effects.after(target, binary.op.text())
                });
            }
            ArithmExpr::Unary(unary) if matches!(unary.op, Token::AddAdd | Token::SubSub) => {
                self.arith_write(id, &unary.x, |effects, target| {
                    Some(effects.script.span(target))
                });
            }
            _ => {}
        }
    }

    fn is_written_only(&self, id: Id) -> bool {
        self.script.tree.role(id) == Role::Left
            && self.script.tree.parent(id).is_some_and(|parent| {
                matches!(self.script.tree.node(parent), Some(Node::Arithm(ArithmExpr::Binary(binary)))
                    if binary.op == Token::Assgn)
            })
    }

    fn after(&self, id: Id, wanted: &str) -> Option<(usize, usize)> {
        if self.script.tree.file_of(id) > 0 {
            return None;
        }
        let (_, end) = self.script.span(id);
        let at = end + self.script.text.get(end..)?.find(wanted)?;
        Some((at, at + wanted.len()))
    }

    fn arith_write(
        &mut self,
        id: Id,
        target: &'a ArithmExpr,
        place: impl FnOnce(&Self, Id) -> Option<(usize, usize)>,
    ) {
        let ArithmExpr::Word(word) = target else {
            return;
        };
        let span = self
            .script
            .tree
            .children(id)
            .next()
            .and_then(|target| place(self, target))
            .unwrap_or_else(|| self.script.span(id));
        let before = self.found.len();
        if let Some(name) = variable(word) {
            self.write(id, name, Value::Number);
        } else if let [WordPart::Param(param)] = word.parts.as_slice()
            && param.naked_index()
            && let Some(name) = words::param_name(param)
        {
            self.add(
                id,
                name,
                Action::Element {
                    value: Value::Number,
                },
            );
        }
        for effect in self.found.iter_mut().skip(before) {
            effect.event.span = span;
        }
    }

    fn command(&mut self, id: Id, command: &'a Command) {
        match command {
            Command::For(clause) => {
                if let Loop::Words(iter) = &clause.header {
                    for name in &iter.names {
                        let span = (crate::tree::offset(name.pos), crate::tree::offset(name.end));
                        let action = Action::Write {
                            value: Value::Items(id),
                            append: false,
                        };
                        let name = Cow::Borrowed(words::name(name));
                        self.push(id, span, name, action, Attributes::default());
                        if let Some(effect) = self.found.last_mut() {
                            effect.first = true;
                        }
                    }
                }
                if clause.select {
                    self.write(id, "REPLY", Value::Unknown);
                }
            }
            Command::Coproc(clause) => {
                let name = clause
                    .name
                    .as_ref()
                    .and_then(words::literal)
                    .unwrap_or(Cow::Borrowed("COPROC"));
                self.write(id, name, Value::Array(None));
            }
            _ => {
                if let Some(call) = self.script.call(id) {
                    let call = call.clone();
                    self.call(&call);
                    for effect in &mut self.found {
                        effect.event.command = Some(id);
                    }
                }
            }
        }
    }

    fn call(&mut self, call: &Call<'a>) {
        match call.name.as_ref() {
            "export" | "readonly" | "declare" | "typeset" | "local" => self.declaration(call),
            "unset" => {
                let parsed = call.parsed();
                if !parsed.has(&["f"]) {
                    self.each(&parsed.operands, Action::Unset);
                }
            }
            "read" => {
                let parsed = call.parsed();
                if let Some(array) = parsed.flag(&["a", "A"]) {
                    self.each(
                        array.value.as_slice(),
                        Action::Write {
                            value: Value::Array(None),
                            append: false,
                        },
                    );
                } else if parsed.operands.is_empty() {
                    self.write(call.id, "REPLY", Value::Unknown);
                }
                self.each(&parsed.operands, UNKNOWN);
            }
            "mapfile" | "readarray" => {
                let parsed = call.parsed();
                let action = Action::Write {
                    value: Value::Array(None),
                    append: false,
                };
                if parsed.operands.is_empty() {
                    self.add(call.id, "MAPFILE", action);
                }
                self.each(parsed.operands.get(..1).unwrap_or_default(), action);
            }
            "printf" => {
                if let Some(name) = call.parsed().flag(&["v"]) {
                    self.each(name.value.as_slice(), UNKNOWN);
                }
            }
            "wait" => {
                if let Some(name) = call.parsed().flag(&["p"]) {
                    self.each(name.value.as_slice(), UNKNOWN);
                }
            }
            "getopts" => {
                let named = Action::Write {
                    value: Value::Name,
                    append: false,
                };
                self.each(
                    &call.args().iter().skip(1).take(1).collect::<Vec<_>>(),
                    named,
                );
                self.write(call.id, "OPTARG", Value::Unknown);
                self.write(call.id, "OPTIND", Value::Number);
            }
            "trap" | "alias" => {
                let is_trap = call.is(&["trap"]);
                for arg in call
                    .args()
                    .iter()
                    .take(if is_trap { 1 } else { usize::MAX })
                {
                    self.read_later(arg.id, self.script.span(arg.id), Some(arg.id));
                }
            }
            "test" | "[" => {
                for pair in call.args().windows(2) {
                    if let [op, name] = pair
                        && op.is("-v")
                    {
                        self.each(&[name], Action::ReadIfSet);
                    }
                }
            }
            _ => {}
        }
    }

    fn each(&mut self, args: &[&Arg<'a>], action: Action) {
        for arg in args {
            let Some(text) = &arg.literal else {
                continue;
            };
            let name = text.split('[').next().unwrap_or_default();
            if !words::is_name(name) {
                continue;
            }
            let action = match action {
                Action::Write { value, .. } if name.len() < text.len() => Action::Element { value },
                action => action,
            };
            self.add(arg.id, name.to_owned(), action);
        }
    }

    fn declaration(&mut self, call: &Call<'a>) {
        let mut attributes = Attributes {
            local: call.is(&["local", "declare", "typeset"]),
            exported: call.is(&["export"]),
            readonly: call.is(&["readonly"]),
            ..Attributes::default()
        };
        let mut printed = false;
        for arg in call.args() {
            let text = arg.literal.as_deref().unwrap_or_default();
            if arg.assign.is_none() && text.starts_with(['-', '+']) {
                printed |=
                    call.is(&["declare", "typeset"]) && text.starts_with('-') && text.contains('p');
                let on = text.starts_with('-');
                for letter in text.chars().skip(1) {
                    attributes.set(letter, on);
                }
                continue;
            }
            if arg.assign.is_some() {
                self.written(arg.id, attributes);
            } else {
                self.assigned_by_word(arg, attributes);
            }
            if let Some(effect) = self.found.last_mut()
                && effect.event.action == Action::Declare
                && printed
            {
                effect.event.action = Action::Read;
            }
        }
    }

    fn assigned_by_word(&mut self, arg: &Arg<'a>, attributes: Attributes) {
        let Some(text) = &arg.literal else {
            return;
        };
        let (name, action) = match text.split_once('=') {
            Some((name, _)) => (name.trim_end_matches('+'), UNKNOWN),
            None => (text.as_ref(), Action::Declare),
        };
        let name = name.split('[').next().unwrap_or_default();
        if words::is_name(name) {
            let span = self.script.span(arg.id);
            self.push(
                arg.id,
                span,
                Cow::Owned(name.to_owned()),
                action,
                attributes,
            );
        }
    }
}

const UNKNOWN: Action = Action::Write {
    value: Value::Unknown,
    append: false,
};

impl Attributes {
    const fn set(&mut self, letter: char, on: bool) {
        match letter {
            'x' => self.exported = on,
            'r' => self.readonly = on,
            'i' => self.integer = on,
            'a' => self.array = on,
            'A' => self.table = on,
            'n' => self.nameref = on,
            'f' | 'F' => self.function = on,
            'g' => {
                self.global = on;
                self.local = !on;
            }
            _ => {}
        }
    }
}

fn variable(word: &rasp_shell::ast::Word) -> Option<&str> {
    match word.parts.as_slice() {
        [WordPart::Lit(lit)] => Some(words::name(lit)).filter(|name| words::is_name(name)),
        _ => None,
    }
}

const fn is_assignment(op: Token) -> bool {
    matches!(
        op,
        Token::Assgn
            | Token::AddAssgn
            | Token::SubAssgn
            | Token::MulAssgn
            | Token::QuoAssgn
            | Token::RemAssgn
            | Token::AndAssgn
            | Token::OrAssgn
            | Token::XorAssgn
            | Token::ShlAssgn
            | Token::ShrAssgn
            | Token::PowAssgn
    )
}

#[must_use]
pub const fn runs_in_place(place: Place) -> bool {
    !matches!(
        place,
        Place::Subshell | Place::CommandSubst | Place::ProcessSubst
    )
}

#[cfg(test)]
mod tests {
    use super::Action;
    use crate::testing::with_script;

    fn trace(text: &str) -> Vec<String> {
        with_script("bash", text, |script| {
            let events = script.events();
            events
                .all
                .iter()
                .map(|event| {
                    let sign = match event.action {
                        action if action.reads() => '?',
                        action if action.writes() => '=',
                        Action::Declare => ':',
                        _ => '!',
                    };
                    let depth = events.scopes_of(event.scope).count() - 1;
                    format!("{}{sign}{}", ">".repeat(depth), event.name)
                })
                .collect()
        })
    }

    #[test]
    fn a_value_is_read_before_its_variable_is_written() {
        assert_eq!(trace("x=$x"), ["?x", "=x"]);
        assert_eq!(trace("for i in $a; do echo $i; done"), ["=i", "?a", "?i"]);
        assert_eq!(trace(": ${x:=$y}"), ["?x", "?y", "=x"]);
        assert_eq!(trace("((x = y + 1, z++))"), ["?y", "=x", "?z", "=z"]);
    }

    #[test]
    fn commands_change_variables() {
        assert_eq!(
            trace("read -r a b; read -ra c; read"),
            ["=a", "=b", "=c", "=REPLY"]
        );
        assert_eq!(trace("printf -v x %s; mapfile -t y"), ["=x", "=y"]);
        assert_eq!(trace("export a b=1; unset a"), [":a", "=b", "!a"]);
        assert_eq!(trace("declare -p a; declare -r b"), ["?a", ":b"]);
        assert_eq!(trace("f() { local x=1; }"), [">=x"]);
        assert_eq!(trace("[[ -v x ]]; test -v y"), ["?x", "?y"]);
        assert_eq!(trace("mapfile x y; exec {a}<b {c}>&-"), ["=x", "=a", "?c"]);
        assert_eq!(trace("trap 'echo $x' 0; PS1='$y'"), ["?x", "?y", "=PS1"]);
        assert_eq!(trace("[[ a -eq $b ]]; [[ c == d ]]"), ["?b", "?a"]);
        assert_eq!(trace("echo $a <$b"), ["?b", "?a"]);
        assert_eq!(trace("echo @($a|${b}c)"), ["?a", "?b"]);
    }

    #[test]
    fn subshells_are_scopes() {
        assert_eq!(
            trace("(a=1) | b=2; c=$(d=1) & e=3"),
            [">>=a", ">=b", ">>=d", ">=c", "=e"]
        );
    }
}
