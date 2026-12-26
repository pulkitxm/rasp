const x = isBlock ? a : /** @type {Options} */ (isBlock ? block : info.as === EMBEDDED_STYLESHEET ? embedded : sheet);
const x = isBlock ? /** @type {Options} */ (isBlock ? block : info.as === EMBEDDED_STYLESHEET ? embedded : sheet) : b;
const x = /** @type {Options} */ (isBlock ? block : info.as === EMBEDDED_STYLESHEET ? embedded : sheet) ? b : c;
const x = isBlock ? a : /** @type {Options} */ (isBlock ? blockThatIsTooLongForTheLineItStartsOn : info.as === EMBEDDED_STYLESHEET ? embedded : sheet);
const x = isBlock ? /** @type {Options} */ (isBlock ? blockThatIsTooLongForTheLineItStartsOn : info.as === EMBEDDED_STYLESHEET ? embedded : sheet) : b;
const x = /** @type {Options} */ (isBlock ? blockThatIsTooLongForTheLineItStartsOn : info.as === EMBEDDED_STYLESHEET ? embedded : sheet) ? b : c;
const x = a ? /** @type {X} */ (b ? c : d) : e;
const x = a ? b : /** @type {X} */ (b ? c : d).foo;
