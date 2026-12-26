// Files, namespaces, types, and type members.
import { comma_sep1, end_kw, keyword_names, keyword_token, kw, kws, modifier_keyword, open_paren_of } from './helpers.js';

// Member items separated by statement terminators.
function members($, item) {
  // A line may start with a stray `:` (`: Inherits Base`).
  return repeat(choice(seq(item, $._terminator), ':'));
}

// The attributes and modifiers of a `MustOverride` signature.
function signature_prefix($) {
  return [
    repeat(field('attributes', $.attribute_list)),
    field('modifiers', alias($._signature_modifiers, $.modifiers)),
  ];
}

export default {
  source_file: ($) => members($, $._file_item),

  _file_item: ($) =>
    choice(
      $.option_statement,
      $.imports_statement,
      $.attribute_statement,
      $.namespace_block,
      $._type_declaration,
    ),

  option_statement: (_) =>
    seq(
      kw('Option'),
      choice(
        seq(
          field('name', kws('Strict', 'Explicit', 'Infer')),
          optional(field('value', kws('On', 'Off'))),
        ),
        seq(field('name', kw('Compare')), field('value', kws('Binary', 'Text'))),
      ),
    ),

  imports_statement: ($) => seq(kw('Imports'), comma_sep1($.imports_clause)),

  imports_clause: ($) =>
    choice(
      seq(field('alias', $.identifier), '=', field('name', $._type_name)),
      field('name', $._type_name),
      // `<xmlns="uri">` or `<xmlns:prefix="uri">`.
      seq(
        '<',
        field('name', $.xml_name),
        '=',
        field('value', $.xml_attribute_value),
        '>',
      ),
    ),

  // An assembly- or module-level attribute block on its own line.
  attribute_statement: ($) => seq('<', comma_sep1(alias($.global_attribute, $.attribute)), '>'),

  global_attribute: ($) =>
    seq(
      field('target', kws('Assembly', 'Module')),
      ':',
      field('name', $._type_name),
      optional(field('arguments', $.argument_list)),
    ),

  namespace_block: ($) =>
    seq(
      kw('Namespace'),
      field('name', $._type_name),
      $._terminator,
      members($, $._namespace_member),
      end_kw($, 'Namespace'),
    ),

  _namespace_member: ($) => choice($.namespace_block, $._type_declaration),

  _type_declaration: ($) =>
    choice(
      $.class_block,
      $.module_block,
      $.structure_block,
      $.interface_block,
      $.enum_block,
      $.delegate_declaration,
    ),

  class_block: ($) => type_block($, 'Class', $._class_member),
  module_block: ($) => type_block($, 'Module', $._class_member),
  structure_block: ($) => type_block($, 'Structure', $._class_member),
  interface_block: ($) => type_block($, 'Interface', $._interface_member),

  enum_block: ($) =>
    seq(
      optional($._declaration_prefix),
      kw('Enum'),
      field('name', $.identifier),
      optional(seq(kw('As'), field('type', $._type))),
      $._terminator,
      members($, $.enum_member),
      end_kw($, 'Enum'),
    ),

  enum_member: ($) =>
    seq(
      repeat(field('attributes', $.attribute_list)),
      field('name', $.identifier),
      optional(seq('=', field('value', $._expression))),
    ),

  _class_member: ($) =>
    choice(
      $._type_declaration,
      $.inherits_statement,
      $.implements_statement,
      $.field_declaration,
      $.method_declaration,
      $.method_signature,
      $.constructor_declaration,
      $.operator_declaration,
      $.property_declaration,
      $.property_signature,
      $.event_declaration,
      $.custom_event_declaration,
      $.declare_declaration,
    ),

  _interface_member: ($) =>
    choice(
      $._type_declaration,
      $.inherits_statement,
      alias($.interface_method, $.method_signature),
      alias($.interface_property, $.property_signature),
      $.event_declaration,
    ),

  inherits_statement: ($) => seq(kw('Inherits'), comma_sep1($._type)),
  implements_statement: ($) => seq(kw('Implements'), comma_sep1($._type)),

  // The leading attributes and modifiers every declaration accepts.
  _declaration_prefix: ($) =>
    choice(
      seq(repeat1(field('attributes', $.attribute_list)), optional(field('modifiers', $.modifiers))),
      field('modifiers', $.modifiers),
    ),

  modifiers: ($) => repeat1($._declaration_modifier),

  _declaration_modifier: ($) =>
    choice(
      $.modifier,
      ...['Async', 'Iterator', 'Static', 'Dim', 'Const'].map((word) => modifier_keyword($, word)),
    ),

  modifier: (_) =>
    keyword_token(
      'Public',
      'Private',
      'Protected',
      'Friend',
      'Shared',
      'Shadows',
      'Overridable',
      'NotOverridable',
      'Overrides',
      'Overloads',
      'ReadOnly',
      'WriteOnly',
      'Default',
      'Partial',
      'MustInherit',
      'NotInheritable',
      'WithEvents',
      'Widening',
      'Narrowing',
    ),

  // The modifiers of a signature, one of which is `MustOverride`.
  _signature_modifiers: ($) =>
    seq(
      repeat($._declaration_modifier),
      modifier_keyword($, 'MustOverride'),
      repeat($._declaration_modifier),
    ),

  field_declaration: ($) =>
    seq(
      repeat(field('attributes', $.attribute_list)),
      field('modifiers', $.modifiers),
      choice(
        comma_sep1(field('declarator', $.variable_declarator)),
        field('declarator', alias($._custom_field, $.variable_declarator)),
      ),
    ),

  // A field named `Custom`, which is a keyword where a member starts.
  _custom_field: ($) =>
    seq(
      field('name', keyword_names($, 'Custom')),
      optional(seq(kw('As'), field('type', $._type))),
      optional(seq('=', field('value', $._expression))),
    ),

  method_declaration: ($) =>
    seq(
      optional($._declaration_prefix),
      $._method_header,
      $._terminator,
      optional(field('body', $.block)),
      end_kw($, 'Sub', 'Function'),
    ),

  // Hidden rules hold the parts of a declaration that follow optional ones. A
  // rule that lists them all itself has separate parse states for each
  // combination of the parts present before.
  _method_header: ($) =>
    seq(
      kws('Sub', 'Function'),
      field('name', $.identifier),
      optional(field('type_parameters', $.type_parameter_list)),
      optional(field('parameters', $.parameter_list)),
      optional($._return_type),
      optional($._method_clauses),
    ),

  _method_clauses: ($) =>
    choice(
      seq(field('handles', $.handles_clause), optional(field('implements', $.implements_clause))),
      field('implements', $.implements_clause),
    ),

  // A `MustOverride` method, which has no body.
  method_signature: ($) =>
    seq(...signature_prefix($), $._method_header),

  interface_method: ($) =>
    seq(optional($._declaration_prefix), $._method_header),

  constructor_declaration: ($) =>
    seq(
      optional($._declaration_prefix),
      kw('Sub'),
      field('name', kw('New')),
      optional(field('parameters', $.parameter_list)),
      $._terminator,
      optional(field('body', $.block)),
      end_kw($, 'Sub'),
    ),

  operator_declaration: ($) =>
    seq(
      optional($._declaration_prefix),
      kw('Operator'),
      field(
        'operator',
        choice(
          '+',
          '-',
          '*',
          '/',
          '\\',
          '^',
          '&',
          '<<',
          '>>',
          '=',
          '<>',
          '<',
          '>',
          '<=',
          '>=',
          kws('Like', 'Mod', 'And', 'Or', 'Xor', 'Not', 'CType', 'IsTrue', 'IsFalse'),
        ),
      ),
      field('parameters', $.parameter_list),
      optional($._return_type),
      $._terminator,
      optional(field('body', $.block)),
      end_kw($, 'Operator'),
    ),

  property_declaration: ($) =>
    seq(
      optional($._declaration_prefix),
      choice(
        seq(
          $._property_header,
          optional(seq($._accessor_newline, members($, $.accessor_declaration), end_kw($, 'Property'))),
        ),
        $._initialized_property,
      ),
    ),

  _property_header: ($) =>
    seq(
      $._property_name,
      optional(seq(kw('As'), repeat(field('attributes', $.attribute_list)), field('type', $._type))),
      optional(field('implements', $.implements_clause)),
    ),

  // Apart from the header above: a property with a value has no accessors, so
  // the value needs no parse states of its own for the line break before them.
  _initialized_property: ($) =>
    seq(
      $._property_name,
      choice(
        seq(
          optional(seq(kw('As'), repeat(field('attributes', $.attribute_list)), field('type', $._type))),
          '=',
          field('value', $._expression),
        ),
        seq(kw('As'), field('value', $.object_creation_expression)),
      ),
      optional(field('implements', $.implements_clause)),
    ),

  _property_name: ($) =>
    seq(kw('Property'), field('name', $._declared_name), optional(field('parameters', $.parameter_list))),

  // A `MustOverride` property, which has no accessors.
  property_signature: ($) => seq(...signature_prefix($), $._property_header),

  interface_property: ($) => seq(optional($._declaration_prefix), $._property_header),

  accessor_declaration: ($) =>
    seq(
      optional($._declaration_prefix),
      field('kind', kws('Get', 'Set')),
      optional(field('parameters', $.parameter_list)),
      $._terminator,
      optional(field('body', $.block)),
      end_kw($, 'Get', 'Set'),
    ),

  event_declaration: ($) =>
    seq(
      optional($._declaration_prefix),
      kw('Event'),
      field('name', $.identifier),
      optional(
        choice(seq(kw('As'), field('type', $._type)), field('parameters', $.parameter_list)),
      ),
      optional(field('implements', $.implements_clause)),
    ),

  custom_event_declaration: ($) =>
    seq(
      optional($._declaration_prefix),
      kw('Custom'),
      kw('Event'),
      field('name', $.identifier),
      kw('As'),
      field('type', $._type),
      optional(field('implements', $.implements_clause)),
      $._terminator,
      members($, $.event_accessor_declaration),
      end_kw($, 'Event'),
    ),

  event_accessor_declaration: ($) =>
    seq(
      repeat(field('attributes', $.attribute_list)),
      field('kind', kws('AddHandler', 'RemoveHandler', 'RaiseEvent')),
      field('parameters', $.parameter_list),
      $._terminator,
      optional(field('body', $.block)),
      end_kw($, 'AddHandler', 'RemoveHandler', 'RaiseEvent'),
    ),

  delegate_declaration: ($) =>
    seq(
      optional($._declaration_prefix),
      kw('Delegate'),
      kws('Sub', 'Function'),
      field('name', $.identifier),
      optional(field('type_parameters', $.type_parameter_list)),
      optional(field('parameters', $.parameter_list)),
      optional($._return_type),
    ),

  declare_declaration: ($) =>
    seq(
      optional($._declaration_prefix),
      kw('Declare'),
      optional(field('charset', kws('Ansi', 'Unicode', 'Auto'))),
      kws('Sub', 'Function'),
      field('name', $.identifier),
      kw('Lib'),
      field('library', $.string_literal),
      optional(seq(kw('Alias'), field('alias', $.string_literal))),
      optional(field('parameters', $.parameter_list)),
      optional($._return_type),
    ),

  _return_type: ($) =>
    seq(kw('As'), repeat(field('attributes', $.attribute_list)), field('return_type', $._type)),

  handles_clause: ($) => seq(kw('Handles'), comma_sep1($.event_reference)),

  event_reference: ($) =>
    seq(
      field('object', choice($.identifier, $.me, $.my_base, $.my_class)),
      repeat1(seq('.', field('event', $.identifier))),
    ),

  implements_clause: ($) => seq(kw('Implements'), comma_sep1($._type_name)),

  _declared_name: ($) => seq($.identifier, optional(token.immediate('!'))),

  parameter_list: ($) => seq('(', optional(comma_sep1($.parameter)), ')'),

  _parameter_modifiers: ($) => repeat1($._parameter_modifier),

  _parameter_modifier: ($) => alias(keyword_token('Optional', 'ByVal', 'ByRef', 'ParamArray'), $.modifier),

  parameter: ($) =>
    seq(
      repeat(field('attributes', $.attribute_list)),
      optional(field('modifiers', alias($._parameter_modifiers, $.modifiers))),
      $._parameter_declarator,
    ),

  _parameter_declarator: ($) =>
    seq(
      field('name', $._declared_name),
      repeat($.array_rank_specifier),
      optional('?'),
      optional(seq(kw('As'), field('type', $._type))),
      optional(seq('=', field('default', $._expression))),
    ),

  type_parameter_list: ($) => seq(...open_paren_of($), comma_sep1($.type_parameter), ')'),

  type_parameter: ($) =>
    seq(
      choice(
        seq(optional(field('variance', kws('In', 'Out'))), field('name', $.identifier)),
        // A parameter named `In` or `Out`, as in `(Of T, out)`.
        field('name', keyword_names($, 'In', 'Out')),
      ),
      optional(
        seq(
          kw('As'),
          choice(
            field('constraint', $._type_constraint),
            seq('{', comma_sep1(field('constraint', $._type_constraint)), '}'),
          ),
        ),
      ),
    ),

  _type_constraint: ($) => choice($.special_constraint, $._type),

  attribute_list: ($) => seq('<', comma_sep1($.attribute), '>'),

  attribute: ($) =>
    seq(
      optional(seq(field('target', kw('Return')), ':')),
      field('name', $._type_name),
      optional(field('arguments', $.argument_list)),
    ),

  variable_declarator: ($) =>
    prec.dynamic(
      1,
      prec.right(
        seq(
          field('name', $._declared_name),
          // `a()`, `a(,)`, and `a(9)` all read as an argument list here.
          repeat(field('bounds', $.argument_list)),
          optional('?'),
          optional(
            choice(
              seq(kw('As'), field('type', $._type)),
              seq(kw('As'), field('value', $.object_creation_expression)),
            ),
          ),
          optional(seq('=', field('value', $._expression))),
        ),
      ),
    ),
};

function type_block($, keyword, member) {
  return seq(
    optional($._declaration_prefix),
    kw(keyword),
    field('name', $.identifier),
    optional(field('type_parameters', $.type_parameter_list)),
    $._terminator,
    members($, member),
    end_kw($, keyword),
  );
}
