// Identifiers, comments, and literals.
import { keyword_token } from './helpers.js';

const QUOTES = '"\\u201C\\u201D\\uFF02';
const QUOTE = `[${QUOTES}]`;
const ESCAPED_QUOTE = `${QUOTE}${QUOTE}`;
const CHARACTER_BODY = `(?:[^${QUOTES}\\u{10000}-\\u{10FFFF}]|${ESCAPED_QUOTE})`;
const STRING_BODY = `${QUOTE}(?:[^${QUOTES}]|${ESCAPED_QUOTE})*${QUOTE}`;

const HORIZONTAL_SPACE = /[ \t\v\f\u00A0\u1680\u2000-\u200A\u202F\u205F\u3000\uFEFF]/;
const INTERPOLATION_BREAK = seq(
  repeat(HORIZONTAL_SPACE),
  optional(/['‘’＇][^\r\n\u0085\u2028\u2029]*/),
  /\r\n?|[\n\u0085\u2028\u2029]/
);

export default {
  _literal: ($) =>
    choice(
      $.integer_literal,
      $.floating_literal,
      $.string_literal,
      $.character_literal,
      $.date_literal,
      $.boolean_literal,
      $.nothing,
      $.interpolated_string_expression,
    ),

  integer_literal: (_) =>
    token(
      seq(
        choice(/&[hH][0-9a-fA-F_]+/, /&[oO][0-7_]+/, /&[bB][01_]+/, /[0-9][0-9_]*/),
        optional(choice(/[uU]?[sSiIlL]/, '%', '&')),
      ),
    ),

  floating_literal: (_) =>
    token(
      choice(
        seq(
          /[0-9][0-9_]*/,
          optional(seq('.', /[0-9][0-9_]*/)),
          optional(/[eE][+-]?[0-9]+/),
          /[fFrRdD@!#]/,
        ),
        seq(
          /[0-9][0-9_]*/,
          '.',
          /[0-9][0-9_]*/,
          optional(/[eE][+-]?[0-9]+/),
          optional(/[fFrRdD@!#]/),
        ),
        seq('.', /[0-9][0-9_]*/, optional(/[eE][+-]?[0-9]+/), optional(/[fFrRdD@!#]/)),
        seq(/[0-9][0-9_]*/, /[eE][+-]?[0-9]+/, optional(/[fFrRdD@!#]/)),
      ),
    ),

  string_literal: (_) => token(new RegExp(STRING_BODY)),

  character_literal: (_) =>
    token(new RegExp(`${QUOTE}${CHARACTER_BODY}${QUOTE}[cC\\uFF43\\uFF23]`, 'u')),

  date_literal: (_) => token(/#[^#\r\n]*#/),

  boolean_literal: (_) => keyword_token('True', 'False'),

  nothing: (_) => keyword_token('Nothing'),

  interpolated_string_expression: ($) =>
    seq(
      alias(token(new RegExp(`\\$${QUOTE}`)), '$"'),
      repeat(choice($.interpolated_text, $.interpolation)),
      alias(token.immediate(new RegExp(QUOTE)), '"'),
    ),

  interpolation: ($) =>
    seq(
      alias(token.immediate(choice('{', '｛')), '{'),
      optional(seq(choice($._uncontinued_interpolation_break, $._interpolation_open_comment), $.interpolation_line_continuation)),
      field('value', $._expression),
      optional(seq(alias(choice(',', '，'), ','), field('alignment', $._expression))),
      optional(seq(alias(choice(':', '：'), ':'), field('format', $.interpolation_format))),
      choice(
        alias(choice('}', '｝'), '}'),
        seq(alias(choice($._uncontinued_interpolation_close, $._interpolation_close_comment), '}'), $.interpolation_line_continuation)
      ),
    ),

  _uncontinued_interpolation_break: (_) => token.immediate(prec(1, INTERPOLATION_BREAK)),

  _uncontinued_interpolation_close: (_) =>
    token.immediate(prec(1, seq(repeat1(INTERPOLATION_BREAK), repeat(HORIZONTAL_SPACE), choice('}', '｝')))),

  // The lexer has already crossed an uncontinued line break. Keep it visible as a missing marker.
  interpolation_line_continuation: (_) => token(/[^\s\S]/),

  // Defined last on purpose: where a keyword and an identifier match the same
  // text and both are valid, the lexer takes the rule defined first, so every
  // keyword must come before this one.
  //
  // A plain name with an optional `$` or `%` type character (`Left$`), or a
  // bracketed name that may spell a keyword (`[Date]`).
  identifier: (_) =>
    /[\p{L}\p{Nl}_][\p{L}\p{Nl}\p{Nd}\p{Mn}\p{Mc}\p{Pc}\p{Cf}]*[$%]?|\[[^\]\r\n]+\]/,
};
