#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const CHAINS: &str = "class A {
  m() {
    this._position = this._editor._getViewModel()?.getPrimaryCursorState().modelState.position;
    this._position = this._editor._getViewModel().getPrimaryCursorState().modelState.position111;
    posit = this._editor._getViewModel()?.getPrimaryCursorState().modelState.position1111111111111;
    this._position = this._editor._getViewModel()?.getPrimaryCursorState().modelState111111111111;
    this._position = this._editor.model?.getPrimaryCursorState.modelState.position22222222222222;
    this._position = this._editor.model()?.getPrimaryCursorState.modelState.position2222222222222;
    this._position = editor?.getPrimaryCursorState.modelState.position2222222222222.selectionStart;
    this._position = editor?.getPrimaryCursorState.modelState(position2222222222222.selectionSt).foo;
    this._position = editor?.getPrimaryCursorState.modelState(position2222222222222.selection).foo.bar;
    this._position = (this._editor._getViewModel()?.getPrimaryCursorState().modelState).position222;
    this._position = this._editor[_getViewModel]?.getPrimaryCursorState[11111].modelState.position22222;
    new (this._editor._getViewModel()?.getPrimaryCursorState().modelState.position.selections.first)();
    use(this._editor._getViewModel()?.getPrimaryCursorState().modelState.position, selections.first);
  }
}
const p = this._editor._getViewModel()?.getPrimaryCursorState().modelState.position1111111111;
const q = this._editor._getViewModel().getPrimaryCursorState().modelState.position11111111111;
";

const NON_NULL: &str = "class A {
  m() {
    this._position = this._editor._getViewModel()?.getPrimaryCursorState().modelState.position!;
    this._position = this._editor._getViewModel()?.getPrimaryCursorState()!.modelState.position!.foo;
    this._position = this._editor._getViewModel()!.getPrimaryCursorState()!.modelState.position!.foo;
  }
}
";

#[test]
fn members_after_an_optional_chain_break_as_in_prettiers_typescript_parser() {
    assert_matches_prettier("chains.ts", CHAINS);
    assert_matches_prettier("chains.tsx", CHAINS);
    assert_matches_prettier("non_null.ts", NON_NULL);
}

#[test]
fn members_after_an_optional_chain_stay_together_as_in_prettiers_babel_parser() {
    assert_matches_prettier("chains.js", CHAINS);
    assert_matches_prettier("chains.mjs", CHAINS);
}
