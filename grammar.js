/**
 * @file Tree-sitter grammar for Visual Basic .NET.
 * @license MIT
 */

import declaration_rules from './grammar/declarations.js';
import statement_rules from './grammar/statements.js';
import expression_rules from './grammar/expressions.js';
import type_rules from './grammar/types.js';
import xml_rules from './grammar/xml.js';
import literal_rules from './grammar/literals.js';

export default grammar({
  name: 'vbnet',
  caseInsensitiveKeywords: true,

  word: ($) => $.identifier,

  // `\s` covers only ASCII whitespace in the generated lexer, so the Unicode
  // spaces and line breaks the scanner knows are listed too.
  extras: ($) => [
    /[\s\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000\uFEFF]/,
    $.comment,
    $.preprocessor_directive,
    $.inactive_preprocessor_branch,
    $._line_continuation,
    $._zero_width_space,
  ],

  // Order is the scanner's TokenType enum in src/scanner.c.
  externals: ($) => [
    // A line break that ends a statement. The scanner emits it only where the
    // parser can end a statement; anywhere else a line break is whitespace,
    // which is how implicit line continuation and blank lines work.
    $._newline,
    // The line break after a property header when the next line starts a
    // `Get` or `Set` accessor.
    $._accessor_newline,
    // A `#If`, `#Region`, `#Const`, ... line.
    $.preprocessor_directive,
    // `'`, a typographic single quote, or the word `REM`, to the end of the
    // line.
    $.comment,
    // ` _` at the end of a line, optionally followed by a comment, which joins
    // the next line to this one.
    $._line_continuation,
    // The `End` of `End Sub`, `End If`, ...: emitted only when a closing
    // keyword follows, so a bare `End` statement inside a block is a different
    // token.
    $._block_end,
    // The `End` of a line that closes a member or a type. It is its own token
    // so that one arriving inside an unclosed block is rejected at the `End`,
    // and recovery can drop the block and keep what follows.
    $._member_end,
    // The `(` of `(Of`, opening a type argument or type parameter list.
    $._open_paren_of,
    // Literal text inside `$"..."`, scanned here so a `'` in it is text and
    // not the start of a comment.
    $.interpolated_text,
    // The format after `:` in an interpolation, scanned for the same reason.
    $.interpolation_format,
    // Never produced: valid only where a query clause can follow, which tells
    // the scanner that a line break before a query keyword continues the
    // query.
    $._query_clause_follows,
    // The parts of an XML literal, scanned here because they can start like an
    // identifier or contain `'`: a name in a tag, the text between tags, an
    // attribute value in either kind of quote, and the starts of `<!-- -->`,
    // `<![CDATA[ ]]>`, and `<? ?>`, in an element's content or as expressions.
    $.xml_name,
    $.xml_text,
    $.xml_attribute_value,
    $._xml_comment_start,
    $._xml_cdata_start,
    $._xml_processing_instruction_start,
    // The `<?xml ...?>` that opens an XML document literal.
    $.xml_declaration,
    // Never produced: valid only where a comment or processing instruction can
    // follow a document literal's root element, which tells the scanner that a
    // line break before one continues the literal.
    $._xml_misc_follows,
    // The lines of a branch that is not parsed: one under a literally false
    // condition, up to the next `#ElseIf`, `#Else`, or `#End If`, or those
    // after the parsed branch, up to `#End If`.
    $.inactive_preprocessor_branch,
    // Never used by a rule: it is only valid while the parser is recovering
    // from an error, which is how the scanner detects that.
    $._error_sentinel,
    $._zero_width_space,
    $._xml_comment_text,
    // The lines of a CDATA section, so that error recovery does not read
    // to the end of the file at each of a run of unterminated sections, and its
    // last line, through the `]]>` or to the end of the file.
    $._xml_cdata_line,
    $._xml_cdata_end,
    $._xml_instruction_text,
    // The empty token before the body of a single-line `Sub` lambda, and the
    // line break before that of a multi-line lambda. They tell the scanner in
    // which kind of lambda a statement is. It ends the one in a single-line
    // lambda with an empty `_newline`, so that the statement has the parse
    // states of any other instead of its own in each expression context.
    $._lambda_start,
    $._lambda_newline,
    // `From` and `Aggregate` where a range variable follows, which starts a
    // query clause. Generated keywords for these would conflict with variables
    // of the same names and repeat most of the parse states of queries. The
    // `From` before a collection initializer is a generated keyword.
    $._query_from,
    $._query_aggregate,
  ],

  // Hidden rules that only group alternatives. Inlining them keeps a hidden
  // node and a reduction per use out of every tree, and leaves the parse
  // table almost the same size.
  inline: ($) => [
    $._statement,
    $._simple_statement,
    $._block_item,
    $._literal,
    $._tuple_element,
    $._type_constraint,
    $._label_name,
    $._xml_content,
    $._xml_attribute,
    $._declaration_modifier,
    $._parameter_modifier,
  ],

  conflicts: ($) => [
    [$._declared_name, $._primary_expression],
    [$.label_statement, $._primary_expression],
    [$._primary_expression],
    [$.member_access_expression],
    [$._ordered_query_member],
    [$.order_by_clause, $._terminal_order_by],
  ],

  rules: {
    ...declaration_rules,
    ...statement_rules,
    ...expression_rules,
    ...type_rules,
    ...xml_rules,
    // Last: it ends with `identifier`, which must follow every keyword.
    ...literal_rules,
  },
});
