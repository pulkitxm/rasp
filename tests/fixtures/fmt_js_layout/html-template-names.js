const a = html`<span tabIndex="0" onClick="x()" readOnly CLASS="b">x</span>`;
const b = html`<my-el tabIndex="0" myProp="1" .tabIndex=${v} ?readOnly=${d}></my-el>`;
const c = html`<INPUT maxLength="3" autoFocus /><svg viewBox="0 0 1 1" tabIndex="0"><foreignObject><DIV tabIndex="0"></DIV></foreignObject></svg>`;
const d = /* HTML */ `<Label htmlFor="x" FOR="y">a</Label><div contentEditable="true"></div>`;
const e = html`<div tabIndex=${i}><DIV>a</DIV></div>`;
const f = html`<${tag} tabIndex="0">a</${tag}>`;
