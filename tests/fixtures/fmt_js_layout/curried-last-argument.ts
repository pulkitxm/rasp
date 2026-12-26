withReducer(on(increment, () => ({ count }) => ({ count: count + 1 })));
x = [on(i, () => ({ c }) => [1])];
f(on(i, ({ c }) => () => ({ c: 1 })));
f(on(<T,>(a: T) => (b: T) => 1), 1);
g(f(({ dispatch }) => (next) => (action) => condition ? someLongConsequentExpression : anotherAlternate));
on(increment, (a) => ({ count, b: { c } }) => ({ count: countThatIsLongEnoughToBreakTheLine + 1, b: 1 }));
on(increment, ({ aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbb, cccccccccccc }) => ({ count }) => { a(); });
createMiddleware(({ dispatch }) => (next) => (action) => { next(action); });
