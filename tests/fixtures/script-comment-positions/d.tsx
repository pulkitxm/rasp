const a = <T,>(x: T /* C1 */) => <A<T /* C2 */> /* C3 */ b={/re\/\/L1/} c={<i>{/* C4 */}// L2</i>} />; // C5
const b = x as /* C6 */ any; const c = <p>don't // L3 `</p>; const d = `/* L4 */`; // C7
