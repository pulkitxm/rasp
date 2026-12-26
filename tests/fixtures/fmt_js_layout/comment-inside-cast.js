fs.readdir = /** @type {Files["readdir"]} */ (
  /**
   * @param {string} _dir directory path
   */
  (_dir, callback) => { setTimeout(() => callback(null, ["/file"])); }
);
class A { x = /** @type {A} */ (
  /** b
   * c */
  foo
); }
const x = { x: /** @type {A} */ (/** b
  * c */ (foo) => 1
) };
const y =
  /**
   * @type {A}
   */ (/** c */ (foo) => 1);
