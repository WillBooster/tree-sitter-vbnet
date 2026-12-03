// Identifiers, comments, and literals.
import { keyword_token } from './helpers.js';

const NARROW_QUOTES = '"\\u201C\\u201D';
const NARROW_QUOTE = `[${NARROW_QUOTES}]`;
const QUOTES = `${NARROW_QUOTES}\\uFF02`;
const QUOTE = `[${QUOTES}]`;
const ESCAPED_QUOTE = `${QUOTE}${QUOTE}`;
const STRING_BODY = `${QUOTE}(?:[^${QUOTES}]|${ESCAPED_QUOTE})*${QUOTE}`;
const CHARACTER_BODY = `(?:[^${QUOTES}\\u{10000}-\\u{10FFFF}]|${ESCAPED_QUOTE})`;
const NARROW_CHARACTER = `${NARROW_QUOTE}(?:[^${QUOTES}]|${NARROW_QUOTE}${NARROW_QUOTE})*${NARROW_QUOTE}[cC]`;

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
        choice(
          /[&＆][hHｈＨ][0-9０-９a-fA-Fａ-ｆＡ-Ｆ_]*[0-9０-９a-fA-Fａ-ｆＡ-Ｆ]/,
          /[&＆][oOｏＯ][0-7０-７_]*[0-7０-７]/,
          /[&＆][bBｂＢ][01０１_]*[01０１]/,
          /[0-9０-９](?:[0-9０-９_]*[0-9０-９])?/
        ),
        optional(choice(/[uUｕＵ]?[sSｓＳiIｉＩlLｌＬ]/, '%', '％', '&', '＆')),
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
    token(
      choice(
        new RegExp(NARROW_CHARACTER),
        new RegExp(`${QUOTE}${CHARACTER_BODY}${QUOTE}[cC\\uFF43\\uFF23]`, 'u'),
      ),
    ),

  date_literal: (_) => token(/#[^#\r\n]*#/),

  boolean_literal: (_) => keyword_token('True', 'False'),

  nothing: (_) => keyword_token('Nothing'),

  interpolated_string_expression: ($) =>
    seq(
      alias(token(new RegExp(`[$＄]${QUOTE}`)), '$"'),
      repeat(choice($.interpolated_text, $.interpolation)),
      alias(token.immediate(new RegExp(QUOTE)), '"'),
    ),

  interpolation: ($) =>
    seq(
      alias(token.immediate(choice('{', '｛')), '{'),
      optional($._uncontinued_interpolation_start),
      field('value', $._expression),
      optional($._uncontinued_interpolation_edge),
      optional(seq(
        alias(choice(',', '，'), ','),
        optional($._uncontinued_interpolation_start),
        field('alignment', choice($.integer_literal, alias($._signed_interpolation_alignment, $.unary_expression))),
        optional($._uncontinued_interpolation_edge)
      )),
      optional(seq(
        alias(choice(':', '：'), ':'),
        optional($._uncontinued_interpolation_start),
        field('format', $.interpolation_format),
        optional($._uncontinued_interpolation_edge)
      )),
      alias(choice('}', '｝'), '}')
    ),

  _signed_interpolation_alignment: ($) =>
    seq(
      field('operator', choice('+', '-', alias('＋', '+'), alias('－', '-'))),
      optional($._uncontinued_interpolation_start),
      field('operand', $.integer_literal)
    ),

  _uncontinued_interpolation_start: ($) => seq($._interpolation_start_break, $.interpolation_line_continuation),

  _uncontinued_interpolation_edge: ($) => seq($._interpolation_edge_break, $.interpolation_line_continuation),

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
