// Identifiers, comments, and literals.
import { keyword_token } from './helpers.js';

export const IDENTIFIER =
  /[\p{L}\p{Nl}_][\p{L}\p{Nl}\p{Nd}\p{Mn}\p{Mc}\p{Pc}\p{Cf}]*[$%&#@]?|\[[^\]\r\n]+\]/;

const QUOTES = '"\\u201C\\u201D';
const QUOTE = `[${QUOTES}]`;
const STRING = `${QUOTE}(?:[^${QUOTES}]|${QUOTE}${QUOTE})*${QUOTE}`;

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
          /&[hH][0-9a-fA-F_]*[0-9a-fA-F]/,
          /&[oO][0-7_]*[0-7]/,
          /&[bB][01_]*[01]/,
          /[0-9](?:[0-9_]*[0-9])?/,
        ),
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

  string_literal: (_) => token(new RegExp(STRING)),

  character_literal: (_) =>
    token(new RegExp(`${STRING}[cC]`)),

  date_literal: (_) => token(/#[^#\r\n]*#/),

  boolean_literal: (_) => keyword_token('True', 'False'),

  nothing: (_) => keyword_token('Nothing'),

  interpolated_string_expression: ($) =>
    seq(
      alias(token(new RegExp(`[$]${QUOTE}`)), '$"'),
      repeat(choice($.interpolated_text, $.interpolation)),
      alias(token.immediate(new RegExp(QUOTE)), '"'),
    ),

  interpolation: ($) =>
    seq(
      token.immediate('{'),
      field('value', $._expression),
      optional(seq(
        ',',
        field('alignment', choice($.integer_literal, alias($._signed_interpolation_alignment, $.unary_expression))),
      )),
      optional(seq(
        ':',
        field('format', $.interpolation_format),
      )),
      '}',
    ),

  _signed_interpolation_alignment: ($) =>
    seq(
      field('operator', choice('+', '-')),
      field('operand', $.integer_literal)
    ),

  // Defined last on purpose: where a keyword and an identifier match the same
  // text and both are valid, the lexer takes the rule defined first, so every
  // keyword must come before this one.
  //
  // A plain name with an optional type character other than `!` (`Left$`,
  // `count&`), or a bracketed name that may spell a keyword (`[Date]`). A `!`
  // after a name is a separate token: the compiler reads it as a type character
  // only when no name follows, which a token cannot look ahead for. Declared
  // names take it in `_declared_name`, and `_primary_expression` takes it when
  // no key follows, as `dictionary_access_expression` needs one.
  identifier: (_) => IDENTIFIER,
};
