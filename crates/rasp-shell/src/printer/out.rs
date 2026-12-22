use crate::tabwriter::ESCAPE;

pub(super) struct Columns {
    pub(super) column: u32,
    pub(super) line_start: bool,
    escaped: bool,
}

impl Columns {
    const fn add(&mut self, byte: u8) {
        match byte {
            b'\n' | 0x0c if self.escaped => self.line_start = false,
            b'\n' | 0x0c => {
                self.column = 0;
                self.line_start = true;
            }
            ESCAPE => self.escaped = !self.escaped,
            b'\t' | 0x0b | b' ' => {}
            _ => self.line_start = false,
        }
        self.column += 1;
    }
}

struct Indenter {
    parent: Option<usize>,
    base: usize,
    first: Option<usize>,
    line: Vec<u8>,
    escaped: bool,
    continued: bool,
}

impl Indenter {
    fn leading_tabs(&self) -> usize {
        self.line.iter().take_while(|byte| **byte == b'\t').count()
    }

    fn end_line(&mut self) -> Vec<u8> {
        let tabs = self.leading_tabs();
        let text = self.line.split_off(tabs);
        self.line.clear();
        let continued = std::mem::take(&mut self.continued);
        if text.len() == 1 {
            return text;
        }
        let indent = match self.first {
            _ if continued => tabs,
            None => {
                self.first = Some(tabs);
                self.base
            }
            Some(first) if tabs < first => self.base,
            Some(first) => tabs - first + self.base,
        };
        let mut out = Vec::with_capacity(indent + text.len() + 2);
        out.push(ESCAPE);
        out.resize(indent + 1, b'\t');
        out.push(ESCAPE);
        out.extend(text);
        out
    }

    fn write(&mut self, byte: u8) -> Option<Vec<u8>> {
        if byte == ESCAPE {
            self.escaped = !self.escaped;
        } else if byte == b'\t' && !self.escaped && self.leading_tabs() < self.line.len() {
            self.line.extend([ESCAPE, b'\t', ESCAPE]);
            return None;
        }
        self.line.push(byte);
        let ends = byte == b'\n' || (byte == 0x0c && !self.escaped);
        ends.then(|| self.end_line())
    }
}

#[derive(Default)]
pub(super) struct Out {
    pub(super) buf: Vec<u8>,
    pub(super) cols: Option<Columns>,
    indenters: Vec<Indenter>,
}

impl Out {
    pub(super) fn new(keep_padding: bool, capacity: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity),
            cols: keep_padding.then_some(Columns {
                column: 1,
                line_start: true,
                escaped: false,
            }),
            indenters: Vec::new(),
        }
    }

    pub(super) fn indented(&mut self, parent: Option<usize>, base: usize) -> usize {
        self.indenters.push(Indenter {
            parent,
            base,
            first: None,
            line: Vec::new(),
            escaped: false,
            continued: false,
        });
        self.indenters.len() - 1
    }

    pub(super) fn continued(&mut self, to: Option<usize>) {
        if let Some(indenter) = to.and_then(|at| self.indenters.get_mut(at)) {
            indenter.continued = true;
        }
    }

    pub(super) fn write(&mut self, to: Option<usize>, bytes: &[u8]) {
        let Some(at) = to else {
            if let Some(cols) = &mut self.cols {
                for byte in bytes {
                    cols.add(*byte);
                }
            }
            self.buf.extend_from_slice(bytes);
            return;
        };
        for byte in bytes {
            let Some(indenter) = self.indenters.get_mut(at) else {
                return;
            };
            let parent = indenter.parent;
            if let Some(line) = indenter.write(*byte) {
                self.write(parent, &line);
            }
        }
    }
}
