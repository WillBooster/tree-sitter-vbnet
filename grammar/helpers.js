// One or more `rule`s separated by `separator`, no trailing separator.
export function sep1(rule, separator) {
  return seq(rule, repeat(seq(separator, rule)));
}

// One or more `rule`s separated by commas.
export function comma_sep1(rule) {
  return sep1(rule, ',');
}

// A case-insensitive keyword. VB keywords match in any letter case, so each
// one is a regular expression with the `i` flag, aliased to its usual
// spelling so queries and trees read `"Dim"` rather than a pattern. The
// grammar's `word` rule makes tree-sitter treat these as keywords: a keyword
// is produced only where the parser can accept it, so a member name such as
// `x.Select` or a variable named `text` still lexes as an identifier.
const keywords = new Map();
export function kw(word) {
  if (!keywords.has(word)) {
    keywords.set(word, alias(new RegExp(word, 'i'), word));
  }
  return keywords.get(word);
}

// One keyword from a list.
export function kws(...words) {
  return choice(...words.map(kw));
}

// A leaf node matching any of `words`, case-insensitively. One token keeps the
// node, its parse-table columns, and a reduction out of every use, where a
// choice of `kw`s would add an inner node per keyword. The words must not be
// keywords of any other rule: the keyword lexer would then match one token for
// both, and the other rule's keyword would never be produced.
export function keyword_token(...words) {
  return new RegExp(words.join('|'), 'i');
}

// A `modifier` leaf for a word that other rules also use as a keyword.
export function modifier_keyword($, word) {
  return alias(new RegExp(word, 'i'), $.modifier);
}

// `End <keyword>`, closing a block. The scanner emits the `End` only when a
// closing keyword follows it, so it never competes with a bare `End`
// statement inside the block.
export function end_kw($, ...words) {
  const end = words.every((word) => BLOCK_CLOSERS.has(word)) ? $._block_end : $._member_end;
  return seq(alias(end, 'End'), kws(...words));
}

// The closers of statement blocks; every other closer ends a member or type.
const BLOCK_CLOSERS = new Set(['If', 'Select', 'While', 'With', 'Try', 'Using', 'SyncLock']);

// `(Of`, opening a type argument or type parameter list. The scanner emits
// the `(` only when `Of` follows it, and `Of` is then an ordinary keyword that
// queries can name.
export function open_paren_of($) {
  return [alias($._open_paren_of, '('), kw('Of')];
}

// Expression precedence, loosest first, following the VB language
// specification's operator precedence table.
export const PREC = {
  lambda: -1,
  query: 0,
  // assignment_statement sits at 1, below every operator.
  xor: 2,
  or: 3,
  and: 4,
  not: 5,
  comparison: 6,
  shift: 7,
  concat: 8,
  additive: 9,
  modulo: 10,
  integer_divide: 11,
  multiplicative: 12,
  unary: 13,
  exponent: 14,
  await: 15,
  postfix: 16,
};
