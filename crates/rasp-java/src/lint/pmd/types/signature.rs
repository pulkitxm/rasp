use std::rc::Rc;

use super::model::{Bound, ClassId, Engine, MethodId, Owner, Prim, RawSig, Shape, Ty, VarId};

struct Reader<'e, 'a, 's> {
    engine: &'e mut Engine<'a, 's>,
    owner: Owner,
    rest: &'static str,
}

impl Reader<'_, '_, '_> {
    fn peek(&self) -> u8 {
        self.rest.bytes().next().unwrap_or(b' ')
    }

    fn skip(&mut self, count: usize) {
        self.rest = self.rest.get(count..).unwrap_or("");
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == byte;
        if found {
            self.skip(1);
        }
        found
    }

    fn until(&mut self, stops: &[char]) -> &'static str {
        let end = self.rest.find(stops).unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at_checked(end).unwrap_or_default();
        self.rest = rest;
        word
    }

    fn ty(&mut self) -> Ty {
        let prim = match self.peek() {
            b'V' => Ty::VOID,
            b'Z' => Prim::Boolean.ty(),
            b'C' => Prim::Char.ty(),
            b'B' => Prim::Byte.ty(),
            b'S' => Prim::Short.ty(),
            b'I' => Prim::Int.ty(),
            b'J' => Prim::Long.ty(),
            b'F' => Prim::Float.ty(),
            b'D' => Prim::Double.ty(),
            b'[' => {
                self.skip(1);
                let component = self.ty();
                return self.engine.intern(Shape::Array(component));
            }
            b'T' => {
                self.skip(1);
                let name = self.until(&[';']);
                self.skip(1);
                return self.engine.lexical_var(self.owner, name);
            }
            b'L' => return self.class(),
            _ => Ty::UNKNOWN,
        };
        self.skip(1);
        prim
    }

    fn class(&mut self) -> Ty {
        self.skip(1);
        let mut name = self.until(&['<', ';', '.']).replace('/', ".");
        let args = self.args();
        let class = self.engine.table_class(&name, args.len());
        let mut ty = self.engine.parameterise(class, &args);
        while self.eat(b'.') {
            name.push('$');
            name.push_str(self.until(&['<', ';', '.']));
            let args = self.args();
            let class = self.engine.table_class(&name, args.len());
            ty = self.engine.select_inner(ty, class, &args);
        }
        self.skip(1);
        ty
    }

    fn args(&mut self) -> Vec<Ty> {
        let mut args = Vec::new();
        if self.eat(b'<') {
            while !self.eat(b'>') && !self.rest.is_empty() {
                let sign = self.peek();
                args.push(match sign {
                    b'*' => {
                        self.skip(1);
                        Ty::ANY
                    }
                    b'+' | b'-' => {
                        self.skip(1);
                        let bound = self.ty();
                        self.engine.wildcard(sign == b'+', bound)
                    }
                    _ => self.ty(),
                });
            }
        }
        args
    }

    fn all(&mut self, mark: u8) -> Vec<Ty> {
        let mut found = Vec::new();
        while self.eat(mark) {
            found.push(self.ty());
        }
        found
    }
}

fn type_end(sig: &str) -> usize {
    let mut depth = 0_usize;
    for (at, byte) in sig.bytes().enumerate() {
        match byte {
            b'[' if depth == 0 => {}
            b'L' | b'T' if depth == 0 => depth = 1,
            b'<' => depth += 1,
            b'>' => depth = depth.saturating_sub(1),
            b';' if depth <= 1 => return at + 1,
            _ if depth == 0 => return at + 1,
            _ => {}
        }
    }
    sig.len()
}

#[expect(
    clippy::match_same_arms,
    reason = "arms are listed by meaning and keep their order"
)]
fn split_vars(sig: &'static str) -> (Vec<(&'static str, &'static str)>, &'static str) {
    let mut vars = Vec::new();
    let Some(mut rest) = sig.strip_prefix('<') else {
        return (vars, sig);
    };
    while let Some((name, _)) = rest.split_once(':') {
        rest = rest.get(name.len()..).unwrap_or("");
        let bounds = rest;
        while let Some(bound) = rest.strip_prefix(':') {
            let end = match bound.bytes().next() {
                Some(b':') => 0,
                Some(b'[' | b'L' | b'T') => type_end(bound),
                _ => 0,
            };
            rest = bound.get(end..).unwrap_or("");
        }
        let length = bounds.len() - rest.len();
        vars.push((name, bounds.get(..length).unwrap_or("")));
        if let Some(rest) = rest.strip_prefix('>') {
            return (vars, rest);
        }
    }
    (vars, "")
}

impl<'a, 's> Engine<'a, 's> {
    const fn reader<'e>(&'e mut self, owner: Owner, rest: &'static str) -> Reader<'e, 'a, 's> {
        Reader {
            engine: self,
            owner,
            rest,
        }
    }

    fn lexical_var(&mut self, owner: Owner, name: &str) -> Ty {
        let mut class = match owner {
            Owner::Method(method) => {
                let vars = self.method_vars(method);
                if let Some(ty) = self.var_named(&vars, name) {
                    return ty;
                }
                Some(self.method(method).owner)
            }
            Owner::Class(class) => Some(class),
        };
        while let Some(current) = class {
            let vars = self.class_vars(current);
            if let Some(ty) = self.var_named(&vars, name) {
                return ty;
            }
            class = self.class(current).outer;
        }
        Ty::ERROR
    }

    pub(super) fn var_named(&self, vars: &[VarId], name: &str) -> Option<Ty> {
        vars.iter()
            .map(|var| &self.vars[var.at()])
            .find(|var| var.name == name)
            .map(|var| var.ty)
    }

    fn table_class(&mut self, name: &str, arity: usize) -> ClassId {
        self.find_class(name)
            .unwrap_or_else(|| self.missing_class(name, arity))
    }

    pub(super) fn table_vars(
        &mut self,
        sig: &'static str,
        owner: Owner,
    ) -> (Rc<[VarId]>, &'static str) {
        let (vars, rest) = split_vars(sig);
        let vars = vars
            .into_iter()
            .map(|(name, bound)| self.add_var(name.into(), owner, Bound::Table(bound)))
            .collect();
        (vars, rest)
    }

    pub(super) fn table_sig(&mut self, method: MethodId, sig: &'static str) -> RawSig {
        let owner = self.method(method).owner;
        let is_constructor = self.method(method).name == "<init>";
        let mut reader = self.reader(Owner::Method(method), split_vars(sig).1);
        reader.skip(1);
        let mut params = Vec::new();
        while !reader.eat(b')') && !reader.rest.is_empty() {
            params.push(reader.ty());
        }
        let mut ret = reader.ty();
        let thrown = reader.all(b'^');
        if is_constructor {
            ret = self.declaration(owner);
        }
        RawSig {
            params: params.into(),
            ret,
            thrown: thrown.into(),
        }
    }

    pub(super) fn table_type(&mut self, sig: &'static str, owner: Owner) -> Ty {
        self.reader(owner, sig).ty()
    }

    pub(super) fn table_bound(&mut self, sig: &'static str, owner: Owner) -> Ty {
        let mut reader = self.reader(owner, sig);
        let mut bounds = Vec::new();
        while reader.eat(b':') {
            if reader.peek() != b':' && !reader.rest.is_empty() {
                bounds.push(reader.ty());
            }
        }
        if bounds.is_empty() {
            return Ty::OBJECT;
        }
        self.glb(&bounds).unwrap_or(Ty::ERROR)
    }

    pub(super) fn load_table_header(&mut self, class: ClassId, header: &'static str) {
        drop(self.class_vars(class));
        let header = header.split(' ').next().unwrap_or("");
        let mut reader = self.reader(Owner::Class(class), split_vars(header).1);
        let mut types = Vec::new();
        while reader.peek() == b'L' {
            types.push(reader.class());
        }
        let class = &mut self.classes[class.at()];
        class.superclass = Some(types.first().copied());
        class.interfaces = Some(types.get(1..).unwrap_or_default().into());
    }
}
