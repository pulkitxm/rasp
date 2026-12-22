use crate::lexer::*;
use crate::Bytes;
use crate::TokenBuf;

impl Lexer {
    pub(crate) fn set_yylval_id(&mut self, id: &str) {
        self.lval = Some(Bytes::new(Vec::from(id)));
    }

    pub(crate) fn set_yylval_literal(&mut self, value: &TokenBuf) {
        self.lval = Some(value.bytes.clone());
    }

    pub(crate) fn set_yylval_num(&mut self, flags: String) {
        self.lval = Some(Bytes::new(Vec::from(flags)));
    }

    pub(crate) fn set_yylval_str(&mut self, value: &TokenBuf) {
        self.lval = Some(value.bytes.clone());
    }

    pub(crate) fn set_yylval_name(&mut self) {
        self.lval = Some(self.tokenbuf.bytes.clone());
    }
}
