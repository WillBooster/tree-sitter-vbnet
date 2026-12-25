// External scanner for tree-sitter-vbnet.
//
// VB ends a statement at a line break, but a line break is ordinary
// whitespace wherever the statement cannot end yet: after a comma, an open
// parenthesis, a binary operator, an attribute, and so on. The scanner
// emits a `_newline` token only where the parser accepts one, which the
// valid-symbol list tells it; anywhere else it declines and the line break is
// skipped as whitespace. That one rule covers implicit line continuation,
// blank lines, and comment lines between statements.
//
// It also emits `#If`/`#Region`/... lines, the parts of an XML literal, the `(` of the `(Of` that opens a
// type argument list (so `Foo(Of T)` and `Foo(x)` part on one token of lookahead),
// the line break that opens a property's `Get`/`Set` accessors, and the
// `End` of a closing line: one token for statement blocks, another for members
// and types.
//
// Comments, ` _` line continuations, and that `End` are scanned here rather
// than by the generated lexer because each of them can start like an
// identifier (`REM`, `_`, `End`). In the generated lexer that overlap stops
// tree-sitter from moving keywords into its keyword table, which leaves every
// keyword in the main lexer and slows every token down.

#include "tree_sitter/alloc.h"
#include "tree_sitter/parser.h"

#include <stdbool.h>
#include <stdint.h>

enum TokenType {
  NEWLINE,
  ACCESSOR_NEWLINE,
  PREPROCESSOR_DIRECTIVE,
  COMMENT,
  LINE_CONTINUATION,
  BLOCK_END,
  MEMBER_END,
  OPEN_PAREN_OF,
  INTERPOLATED_TEXT,
  INTERPOLATION_FORMAT,
  QUERY_CLAUSE_FOLLOWS,
  XML_NAME,
  XML_TEXT,
  XML_ATTRIBUTE_VALUE,
  XML_COMMENT_START,
  XML_CDATA,
  XML_PROCESSING_INSTRUCTION_START,
  XML_DECLARATION,
  XML_MISC_FOLLOWS,
  INACTIVE_PREPROCESSOR_BRANCH,
  ERROR_SENTINEL,
  ZERO_WIDTH_SPACE,
  XML_COMMENT_TEXT,
  XML_INSTRUCTION_TEXT,
  LAMBDA_START,
  LAMBDA_NEWLINE,
  QUERY_FROM,
  QUERY_AGGREGATE,
};

#define WORD_MAX 16

// The branch of an `#If` that a `#` line opens and the parser does not see.
typedef enum {
  PARSED_BRANCH,
  // Under a condition that is literally false: up to the next `#ElseIf`,
  // `#Else`, or `#End If`.
  FALSE_BRANCH,
  // After the parsed branch: from an `#ElseIf` or `#Else` to the `#End If`.
  LATER_BRANCH,
} Branch;

// A lambda whose body is open.
typedef enum {
  NO_LAMBDA,
  // A single-line `Sub` lambda.
  LINE_LAMBDA,
  // One whose body is an `If`, which a `:` or an `Else` continues instead of ending.
  LINE_IF_LAMBDA,
  // A multi-line lambda inside a single-line one. Its statements end as they do elsewhere.
  BLOCK_LAMBDA,
} Lambda;
#define LAMBDA_BITS 2

typedef struct {
  // Preserve directive eligibility across trivia. get_column counts only LF,
  // while VB also recognizes other physical line breaks.
  bool directive_follows;
  // The branch that holds code and is the next token.
  Branch inactive_branch_follows;
  // Set after a skipped false branch: the `#ElseIf` or `#Else` that ends it
  // opens a branch that can be parsed. It lasts until that line.
  bool false_so_far;
  // VB trivia after the root can end an XML document. Remember that boundary
  // across tokens so later markup cannot attach to the completed document.
  bool literal_ended;
  // The open lambdas from the outermost single-line one inwards, two bits each, the innermost lowest. Only the
  // innermost sixteen are kept.
  uint32_t lambdas;
} Scanner;

void *tree_sitter_vbnet_external_scanner_create(void) { return ts_calloc(1, sizeof(Scanner)); }
void tree_sitter_vbnet_external_scanner_destroy(void *payload) { ts_free(payload); }
unsigned tree_sitter_vbnet_external_scanner_serialize(void *payload, char *buffer) {
  Scanner *scanner = payload;
  unsigned state = scanner->directive_follows | scanner->false_so_far << 1 |
                   (unsigned)scanner->inactive_branch_follows << 2 | scanner->literal_ended << 4;
  buffer[0] = (char)state;
  unsigned length = state != 0;
  for (uint32_t lambdas = scanner->lambdas; lambdas; lambdas >>= 8) {
    length = length ? length : 1;
    buffer[length++] = (char)lambdas;
  }
  return length;
}
void tree_sitter_vbnet_external_scanner_deserialize(void *payload, const char *buffer,
                                                     unsigned length) {
  Scanner *scanner = payload;
  unsigned state = length > 0 ? (unsigned char)buffer[0] : 0;
  scanner->directive_follows = state & 1;
  scanner->false_so_far = state & 2;
  scanner->inactive_branch_follows = (Branch)(state >> 2 & 3);
  scanner->literal_ended = state & 16;
  scanner->lambdas = 0;
  for (unsigned i = length; i > 1; i--) {
    scanner->lambdas = scanner->lambdas << 8 | (unsigned char)buffer[i - 1];
  }
}

static inline void skip(TSLexer *lexer) { lexer->advance(lexer, true); }
static inline void consume(TSLexer *lexer) { lexer->advance(lexer, false); }

static inline bool is_line_break(int32_t c) {
  return c == '\n' || c == '\r' || c == 0x2028 || c == 0x2029 || c == 0x85;
}

static inline bool is_horizontal_space(int32_t c) {
  return c == ' ' || c == '\t' || c == '\f' || c == '\v' || c == 0xA0 || c == 0x1680 ||
         (c >= 0x2000 && c <= 0x200B) || c == 0x202F || c == 0x205F || c == 0x3000 ||
         c == 0xFEFF;
}

static bool is_xml_space(int32_t c) {
  return c == ' ' || c == '\t' || c == '\r' || c == '\n';
}

static inline bool is_continuation_space(int32_t c) {
  return is_horizontal_space(c) && c != '\v' && c != '\f' && c != 0xFEFF;
}

static inline bool is_ascii_letter(int32_t c) {
  return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z');
}

static inline bool is_interpolated_delimiter(int32_t c);

static inline bool is_comment_start(int32_t c) {
  return c == '\'' || c == 0x2018 || c == 0x2019 || c == 0xFF07;
}

// U+200B and U+FEFF can continue an identifier even where VB also accepts them as trivia.
static inline bool is_identifier_char(int32_t c) {
  if (c >= 0xFF01 && c <= 0xFF5E) {
    c -= 0xFEE0;
  }
  return is_ascii_letter(c) || (c >= '0' && c <= '9') || c == '_' || c == 0x200B || c == 0xFEFF ||
         (c > 0x7F && !is_horizontal_space(c) && !is_line_break(c) &&
          !is_interpolated_delimiter(c) && !is_comment_start(c));
}


// Consumes one line break, treating `\r\n` as one.
static void advance_line_break(TSLexer *lexer, bool skipping) {
  bool carriage_return = lexer->lookahead == '\r';
  lexer->advance(lexer, skipping);
  if (carriage_return && lexer->lookahead == '\n') {
    lexer->advance(lexer, skipping);
  }
}

static void advance_to_line_end(TSLexer *lexer, bool skipping) {
  while (!lexer->eof(lexer) && !is_line_break(lexer->lookahead)) {
    lexer->advance(lexer, skipping);
  }
}

static void skip_horizontal_space(TSLexer *lexer) {
  while (is_horizontal_space(lexer->lookahead)) {
    consume(lexer);
  }
}

static bool read_explicit_continuation_prefix(TSLexer *lexer) {
  consume(lexer);
  while (is_continuation_space(lexer->lookahead)) {
    consume(lexer);
  }
  if (is_comment_start(lexer->lookahead)) {
    advance_to_line_end(lexer, false);
  }
  return is_line_break(lexer->lookahead);
}

// Reads an ASCII word, lowercased, into `word`. Returns false when the word
// is longer than the buffer or is followed by a non-ASCII identifier
// character, so a longer identifier never matches a keyword prefix.
static bool read_word(TSLexer *lexer, char word[WORD_MAX + 1]) {
  unsigned length = 0;
  while (is_identifier_char(lexer->lookahead)) {
    int32_t c = lexer->lookahead;
    if (!is_ascii_letter(c) || length == WORD_MAX) {
      // A caller that declines rests on the whole of a multi-byte character,
      // and only its first byte is counted as looked ahead until it is read.
      if (c > 0x7F) {
        consume(lexer);
      }
      word[0] = '\0';
      return false;
    }
    word[length++] = (char)(c | 0x20);
    consume(lexer);
  }
  word[length] = '\0';
  return length > 0;
}

static bool word_is(const char *word, const char *expected) {
  while (*word && *word == *expected) {
    word++;
    expected++;
  }
  return *word == '\0' && *expected == '\0';
}

static bool word_in(const char *word, const char *const *words, unsigned count) {
  for (unsigned i = 0; i < count; i++) {
    if (word_is(word, words[i])) {
      return true;
    }
  }
  return false;
}

// The keywords after `End` on a line that closes a statement block, and on
// one that closes a member or a type.
static const char *const block_closers[] = {
    "if", "select", "while", "with", "try", "using", "synclock",
};
#define BLOCK_CLOSER_COUNT (sizeof(block_closers) / sizeof(block_closers[0]))
static const char *const member_closers[] = {
    "sub",       "function", "class",      "module",        "structure",  "interface",
    "enum",      "namespace", "property",  "get",           "set",        "event",
    "operator",  "addhandler", "removehandler", "raiseevent",
};
#define MEMBER_CLOSER_COUNT (sizeof(member_closers) / sizeof(member_closers[0]))

static bool read_directive_word(TSLexer *lexer, char word[WORD_MAX + 1]) {
  unsigned length = 0;
  while (is_ascii_letter(lexer->lookahead)) {
    if (length == WORD_MAX) {
      word[0] = '\0';
      return false;
    }
    word[length++] = (char)(lexer->lookahead | 0x20);
    consume(lexer);
  }
  word[length] = '\0';
  int32_t c = lexer->lookahead;
  if ((c >= '0' && c <= '9') || c == '_') {
    word[0] = '\0';
    return false;
  }
  return length > 0;
}

static bool line_starts_accessor(TSLexer *lexer, char word[WORD_MAX + 1]);

// The answer for the first line of code after an `#Else` that has no `#End If`:
// that code is parsed, but the lexer is at the end of the file by the time the
// missing `#End If` is known, so the line is tested on the way.
typedef struct {
  // Set once the first line of code in the branch has been tested. `answer`
  // means nothing without it.
  bool tested;
  // Set when the branch ran to the end of the file.
  bool unterminated;
  bool answer;
  // The lookahead's own copy of the scanner's flag of the same name.
  bool false_so_far;
} Probe;

// Tests the line at the lexer when it holds code: not a comment.
static void probe_line(TSLexer *lexer, Probe *probe) {
  char word[WORD_MAX + 1] = "";
  if (is_comment_start(lexer->lookahead)) {
    return;
  }
  if (read_word(lexer, word) && word_is(word, "rem")) {
    return;
  }
  probe->tested = true;
  probe->answer = line_starts_accessor(lexer, word);
}

static inline bool opens_later_branch(const char *word) {
  return word_is(word, "else") || word_is(word, "elseif");
}

// Whether nothing but a comment is left of a line: the lexer is at its end or at
// `'`, a typographic quote, or `REM`. Reads no further than that.
static bool at_line_end_or_comment(TSLexer *lexer) {
  int32_t c = lexer->lookahead;
  if (lexer->eof(lexer) || is_line_break(c) || is_comment_start(c)) {
    return true;
  }
  char word[WORD_MAX + 1];
  return read_word(lexer, word) && word_is(word, "rem");
}

// Whether the rest of an `#If` or `#ElseIf` line is a condition that is
// literally false: `False` or `0`, then an optional `Then` and comment. No
// other condition is evaluated.
static bool read_false_condition(TSLexer *lexer) {
  char word[WORD_MAX + 1];
  skip_horizontal_space(lexer);
  if (lexer->lookahead == '0') {
    consume(lexer);
    if (is_identifier_char(lexer->lookahead)) {
      return false;
    }
  } else {
    if (!read_directive_word(lexer, word) || !word_is(word, "false") ||
        (is_identifier_char(lexer->lookahead))) {
      return false;
    }
  }
  skip_horizontal_space(lexer);
  if ((lexer->lookahead | 0x20) != 't') {
    return at_line_end_or_comment(lexer);
  }
  if (!read_directive_word(lexer, word) || !word_is(word, "then") ||
      (is_identifier_char(lexer->lookahead))) {
    return false;
  }
  skip_horizontal_space(lexer);
  return at_line_end_or_comment(lexer);
}

// Reads the rest of a `#` line whose keyword is `word` and returns the branch
// it opens. `false_so_far` says whether every branch before an `#ElseIf` or
// `#Else` was false, and is brought up to date.
static Branch read_directive_rest(TSLexer *lexer, const char *word, bool *false_so_far) {
  Branch branch = PARSED_BRANCH;
  if (word_is(word, "if")) {
    *false_so_far = false;
    if (read_false_condition(lexer)) {
      branch = FALSE_BRANCH;
    }
  } else if (opens_later_branch(word)) {
    if (!*false_so_far) {
      branch = LATER_BRANCH;
    } else {
      *false_so_far = false;
      bool conditional = word_is(word, "elseif");
      if (!conditional) {
        // `#Else If` is `#ElseIf`.
        char next[WORD_MAX + 1];
        skip_horizontal_space(lexer);
        conditional = read_directive_word(lexer, next) && word_is(next, "if");
      }
      if (conditional && read_false_condition(lexer)) {
        branch = FALSE_BRANCH;
      }
    }
  }
  advance_to_line_end(lexer, false);
  return branch;
}

// How the reading of a branch that is not parsed ended.
typedef struct {
  // Set when the directive line that ends the branch was found.
  bool closed;
  // Set when the branch holds more than whitespace.
  bool content;
  // The keyword of that line when it is an `#ElseIf` or `#Else` ending a false
  // branch, with the lexer just past it; otherwise null.
  const char *later;
} BranchEnd;

// Reads the lines of a branch that is not parsed, from the start of its first
// line to the directive that ends it, which it stops on: `#End If`, or for a
// false branch also an `#ElseIf` or `#Else`. A branch with no such line is not
// skipped: while one is being typed, or after a mistyped closer, the code stays
// parsed. `#If` blocks nested in the branch are read through. With `mark`, the
// end of the token is marked after each character that is not whitespace. A
// `probe` is given the first line of code that is parsed if the branch turns out
// to have no end, and is told when that is so.
static BranchEnd read_inactive_branch(TSLexer *lexer, Branch branch, bool mark, Probe *probe) {
  unsigned depth = 0;
  bool content = false;
  // For the probe: the depth of the outermost nested `#If` whose current branch
  // is not parsed, or zero; whether that is a false branch, which an `#ElseIf`
  // or `#Else` can end; and whether a line had been tested when it began.
  unsigned hidden = 0;
  bool hidden_false = false;
  bool tested_before = false;
  for (;;) {
    skip_horizontal_space(lexer);
    if (lexer->eof(lexer)) {
      break;
    }
    if (lexer->lookahead == '#') {
      consume(lexer);
      skip_horizontal_space(lexer);
      char word[WORD_MAX + 1];
      if (read_directive_word(lexer, word)) {
        if (word_is(word, "end")) {
          skip_horizontal_space(lexer);
          if (read_directive_word(lexer, word) && word_is(word, "if")) {
            if (depth == 0) {
              return (BranchEnd){.closed = true, .content = content};
            }
            // That branch is closed, so it is not parsed: what was tested in it
            // does not count.
            if (probe && depth == hidden) {
              probe->tested = tested_before;
              hidden = 0;
            }
            depth--;
          }
        } else if (depth == 0 && branch == FALSE_BRANCH && opens_later_branch(word)) {
          return (BranchEnd){.closed = true,
                             .content = content,
                             .later = word_is(word, "else") ? "else" : "elseif"};
        } else {
          bool opens = word_is(word, "if");
          if (opens) {
            depth++;
          }
          if (probe && depth > 0 && (opens || opens_later_branch(word)) &&
              (hidden == 0 || hidden == depth)) {
            bool false_so_far = hidden == depth && hidden_false;
            Branch nested = read_directive_rest(lexer, word, &false_so_far);
            if (nested == PARSED_BRANCH) {
              if (hidden == depth) {
                probe->tested = tested_before;
                hidden = 0;
              }
            } else {
              if (hidden == 0) {
                hidden = depth;
                tested_before = probe->tested;
              }
              hidden_false = nested == FALSE_BRANCH;
            }
          }
        }
      }
      content = true;
      if (mark) {
        lexer->mark_end(lexer);
      }
    } else if (probe && !probe->tested && !is_line_break(lexer->lookahead)) {
      probe_line(lexer, probe);
    }
    while (!lexer->eof(lexer) && !is_line_break(lexer->lookahead)) {
      bool space = is_horizontal_space(lexer->lookahead);
      consume(lexer);
      if (!space) {
        content = true;
        if (mark) {
          lexer->mark_end(lexer);
        }
      }
    }
    if (lexer->eof(lexer)) {
      break;
    }
    advance_line_break(lexer, false);
  }
  if (probe) {
    probe->unterminated = true;
  }
  return (BranchEnd){.content = content};
}

// Passes the branches that are not parsed after a directive line that has been
// read and opens `branch`, and the directive lines that end them. A branch with
// no end is read to the end of the file, although it is parsed: lookahead
// cannot go back, so `probe` holds the answer for it.
static void pass_inactive_branches(TSLexer *lexer, Branch branch, bool *false_so_far,
                                   Probe *probe) {
  while (branch != PARSED_BRANCH && is_line_break(lexer->lookahead)) {
    advance_line_break(lexer, false);
    if (probe) {
      probe->tested = false;
    }
    BranchEnd end = read_inactive_branch(lexer, branch, false, probe);
    if (end.later) {
      *false_so_far = true;
      branch = read_directive_rest(lexer, end.later, false_so_far);
    } else {
      advance_to_line_end(lexer, false);
      branch = PARSED_BRANCH;
    }
  }
}

// Reads the keyword and the rest of a directive line, after its `#` and spaces,
// and passes what it opens.
static void pass_directive(TSLexer *lexer, bool *false_so_far, Probe *probe) {
  char word[WORD_MAX + 1];
  read_directive_word(lexer, word);
  Branch branch = read_directive_rest(lexer, word, false_so_far);
  pass_inactive_branches(lexer, branch, false_so_far, probe);
}

// Looks past a token that ended with a line break for a directive at the start
// of the new line. Used only for lookahead, so everything it reads is
// discarded; it leaves a directive line consumed, with any branches it opens
// that are not parsed, as `skip_to_next_word` would.
static bool note_directive(TSLexer *lexer, Scanner *scanner, bool *false_so_far, Probe *probe) {
  if (lexer->lookahead != '#') {
    return true;
  }
  consume(lexer);
  skip_horizontal_space(lexer);
  scanner->directive_follows = is_ascii_letter(lexer->lookahead);
  pass_directive(lexer, false_so_far, probe);
  return false;
}

// Moves past blank lines, comment lines (`REM` ones too), and preprocessor
// lines, then reads the first word of the next line that holds code into
// `word`, which is left empty when that line starts with something else. Used
// only for lookahead past the end of a token, so everything it reads is
// discarded.
static void skip_to_next_word(TSLexer *lexer, char word[WORD_MAX + 1], Probe *probe) {
  for (;;) {
    skip_horizontal_space(lexer);
    int32_t c = lexer->lookahead;
    if (lexer->eof(lexer)) {
      break;
    }
    if (is_line_break(c)) {
      advance_line_break(lexer, false);
    } else if (c == '_') {
      // A ` _` continuation joins the next line to this one. The lookahead
      // stops at a `_` with anything else after it, such as the one that
      // begins a name like `_take`.
      consume(lexer);
      skip_horizontal_space(lexer);
      if (!is_line_break(lexer->lookahead)) {
        break;
      }
      advance_line_break(lexer, false);
    } else if (c == '#') {
      // Branches that are not parsed are passed with the line that opens them.
      consume(lexer);
      skip_horizontal_space(lexer);
      pass_directive(lexer, &probe->false_so_far, probe);
    } else if (is_comment_start(c)) {
      advance_to_line_end(lexer, false);
    } else if (read_word(lexer, word) && word_is(word, "rem")) {
      advance_to_line_end(lexer, false);
    } else {
      return;
    }
  }
  word[0] = '\0';
}

// A name in a statement can begin a member access, an assignment, or a call.
// Some query clauses can also begin with a nonempty parenthesized expression.
static bool follows_as_statement(TSLexer *lexer) {
  // `.`, `!`, and the `?` of `?.` or `?(`.
  if (lexer->lookahead == '.' || lexer->lookahead == '!' || lexer->lookahead == '?') {
    return true;
  }
  skip_horizontal_space(lexer);
  int32_t c = lexer->lookahead;
  if (c == '=') {
    return true;
  }
  if (c == '(') {
    consume(lexer);
    skip_horizontal_space(lexer);
    return lexer->lookahead == ')';
  }
  if (c == '<' || c == '>') {
    // `<<=` and `>>=`.
    consume(lexer);
    if (lexer->lookahead != c) {
      return false;
    }
  } else if (c != '+' && c != '-' && c != '*' && c != '/' && c != '\\' && c != '^' && c != '&') {
    return false;
  }
  consume(lexer);
  return lexer->lookahead == '=';
}

// Whether a line starting with `word` continues a query: `word` is a query
// operator keyword used as one. `Select Case` starts a statement, not a
// `Select` clause.
static bool line_continues_query(TSLexer *lexer, char word[WORD_MAX + 1]) {
  if (word_is(word, "select")) {
    skip_horizontal_space(lexer);
    char next[WORD_MAX + 1];
    return !(read_word(lexer, next) && word_is(next, "case"));
  }
  static const char *const operators[] = {
      "where", "order", "group", "join", "aggregate", "let",
      "distinct", "skip", "take", "from", "into",
  };
  for (unsigned i = 0; i < sizeof(operators) / sizeof(operators[0]); i++) {
    if (word_is(word, operators[i])) {
      return !follows_as_statement(lexer);
    }
  }
  return false;
}

// Passes an attribute block from its `<` through its `>`, over line breaks only
// with `multiline`.
static void pass_attribute_block(TSLexer *lexer, bool multiline) {
  while (!lexer->eof(lexer) && lexer->lookahead != '>') {
    if (lexer->lookahead == '"') {
      consume(lexer);
      while (!lexer->eof(lexer) && lexer->lookahead != '"' && !is_line_break(lexer->lookahead)) {
        consume(lexer);
      }
    }
    if (!is_line_break(lexer->lookahead)) {
      consume(lexer);
    } else if (multiline) {
      advance_line_break(lexer, false);
    } else {
      return;
    }
  }
  if (lexer->lookahead == '>') {
    consume(lexer);
  }
}

// Whether `word` and what follows it on its line are access modifiers and then
// `Get` or `Set`.
static bool words_start_accessor(TSLexer *lexer, char word[WORD_MAX + 1]) {
  while (word_is(word, "public") || word_is(word, "private") || word_is(word, "protected") ||
         word_is(word, "friend")) {
    skip_horizontal_space(lexer);
    read_word(lexer, word);
  }
  return word_is(word, "get") || word_is(word, "set");
}

// `words_start_accessor` for one line, which may open with attribute blocks.
static bool line_starts_accessor(TSLexer *lexer, char word[WORD_MAX + 1]) {
  while (word[0] == '\0' && lexer->lookahead == '<') {
    pass_attribute_block(lexer, false);
    skip_horizontal_space(lexer);
    read_word(lexer, word);
  }
  return words_start_accessor(lexer, word);
}

// Whether the next line of code starts a property accessor: optional
// attribute blocks and access modifiers, then `Get` or `Set`. With
// `in_attribute`, the lexer is already past the `<` of the first block.
static bool next_line_starts_accessor(TSLexer *lexer, Probe *probe, bool in_attribute) {
  char word[WORD_MAX + 1];
  if (in_attribute) {
    pass_attribute_block(lexer, true);
  }
  skip_to_next_word(lexer, word, probe);
  while (word[0] == '\0' && lexer->lookahead == '<') {
    pass_attribute_block(lexer, true);
    skip_to_next_word(lexer, word, probe);
  }
  return probe->unterminated ? probe->tested && probe->answer
                             : words_start_accessor(lexer, word);
}

static bool consume_word(TSLexer *lexer, const char *expected);

static bool skip_blank_lines(TSLexer *lexer) {
  bool xml_space = true;
  while (is_horizontal_space(lexer->lookahead) || is_line_break(lexer->lookahead)) {
    xml_space = xml_space && is_xml_space(lexer->lookahead);
    consume(lexer);
  }
  return xml_space;
}

static bool starts_xml_misc(TSLexer *lexer) {
  consume(lexer);
  return lexer->lookahead == '?' || consume_word(lexer, "!--");
}

static bool skip_continuation_indent(TSLexer *lexer, bool *xml_space, bool *external_space) {
  bool saw_space = false;
  bool valid = true;
  while (is_horizontal_space(lexer->lookahead)) {
    saw_space = true;
    valid = valid && is_continuation_space(lexer->lookahead);
    *xml_space = *xml_space && is_xml_space(lexer->lookahead);
    *external_space |= lexer->lookahead == 0x200B;
    consume(lexer);
  }
  return saw_space && valid;
}

static bool scan_query_line(TSLexer *lexer, bool indented, bool *needs_token) {
  bool xml_space = true;
  while (lexer->lookahead == '_' && indented && read_explicit_continuation_prefix(lexer)) {
    advance_line_break(lexer, false);
    *needs_token = true;
    indented = skip_continuation_indent(lexer, &xml_space, needs_token);
  }
  char word[WORD_MAX + 1];
  if (!read_word(lexer, word)) {
    return false;
  }
  // The scanner reads these words, so it needs a token to get to them.
  *needs_token = *needs_token || word_is(word, "from") || word_is(word, "aggregate");
  return line_continues_query(lexer, word);
}

static inline Lambda innermost_lambda(const Scanner *scanner) {
  return (Lambda)(scanner->lambdas & ((1 << LAMBDA_BITS) - 1));
}

static inline void open_lambda(Scanner *scanner, Lambda lambda) {
  scanner->lambdas = scanner->lambdas << LAMBDA_BITS | lambda;
}

static inline bool in_line_lambda(const Scanner *scanner) {
  Lambda lambda = innermost_lambda(scanner);
  return lambda == LINE_LAMBDA || lambda == LINE_IF_LAMBDA;
}

// Ends the statement that is the body of a single-line `Sub` lambda with an empty token at `end`, before the space that
// precedes what ends it.
static bool finish_lambda(TSLexer *lexer, Scanner *scanner, const TSLexerCheckpoint *end) {
  lexer->mark_end_at(lexer, end);
  scanner->lambdas >>= LAMBDA_BITS;
  lexer->result_symbol = NEWLINE;
  return true;
}

// Whether the character at the lexer can begin what ends the body of a single-line `Sub` lambda on its line.
static bool may_end_lambda(TSLexer *lexer) {
  int32_t c = lexer->lookahead;
  return lexer->eof(lexer) || c == ')' || c == ',' || c == '}' || c == '%' || c == ':' || is_comment_start(c) ||
         (c | 0x20) == 'e' || (c | 0x20) == 'i' || (c | 0x20) == 'r';
}

static bool scan_lambda_end(TSLexer *lexer, Scanner *scanner, const TSLexerCheckpoint *end) {
  int32_t c = lexer->lookahead;
  bool is_if = innermost_lambda(scanner) == LINE_IF_LAMBDA;
  char word[WORD_MAX + 1];
  bool ends = true;
  if (c == '%') {
    consume(lexer);
    ends = lexer->lookahead == '>';
  } else if (c == ':') {
    ends = !is_if;
  } else if (is_ascii_letter(c)) {
    ends = read_word(lexer, word) &&
           (word_is(word, "rem") || word_is(word, "implements") || (!is_if && word_is(word, "else")));
  }
  return ends && finish_lambda(lexer, scanner, end);
}

static bool scan_line_break(TSLexer *lexer, Scanner *scanner, const bool *valid_symbols,
                            bool error_recovery, bool xml_space, const TSLexerCheckpoint *start) {
  advance_line_break(lexer, false);
  lexer->mark_end(lexer);
  bool accessor = valid_symbols[ACCESSOR_NEWLINE];
  bool needs_token = false;
  bool indented = skip_continuation_indent(lexer, &xml_space, &needs_token);
  bool adjacent = !is_line_break(lexer->lookahead) && lexer->lookahead != '#';
  Probe probe = {.false_so_far = scanner->false_so_far};
  xml_space = note_directive(lexer, scanner, &probe.false_so_far, accessor ? &probe : NULL) && xml_space;
  // Whether the line that follows is a comment or processing instruction that
  // may belong to a document literal. A `'` comment or a `#` line before one
  // ends the literal, so neither is passed.
  bool markup_line = false;
  bool misc_follows = false;
  if (!scanner->directive_follows) {
    xml_space = skip_blank_lines(lexer) && xml_space;
    if (lexer->lookahead == '<') {
      markup_line = true;
      misc_follows = xml_space && starts_xml_misc(lexer);
    }
  }
  if (error_recovery) {
    while (in_line_lambda(scanner)) {
      scanner->lambdas >>= LAMBDA_BITS;
    }
    lexer->result_symbol = NEWLINE;
    return true;
  }
  if (valid_symbols[LAMBDA_NEWLINE]) {
    if (scanner->lambdas) {
      open_lambda(scanner, BLOCK_LAMBDA);
    }
    lexer->result_symbol = LAMBDA_NEWLINE;
    return true;
  }
  if (misc_follows && valid_symbols[XML_MISC_FOLLOWS] && !scanner->literal_ended) {
    // The literal goes on. As for a query clause below, the generated lexer
    // could not read what follows, so the break is a continuation.
    lexer->result_symbol = LINE_CONTINUATION;
    return true;
  }
  if (accessor) {
    // A `<` that opened no markup opens an attribute block.
    if (next_line_starts_accessor(lexer, &probe, markup_line)) {
      lexer->result_symbol = ACCESSOR_NEWLINE;
      return true;
    }
  } else if (adjacent && !markup_line && valid_symbols[QUERY_CLAUSE_FOLLOWS] &&
             scan_query_line(lexer, indented, &needs_token)) {
    if (needs_token && valid_symbols[LINE_CONTINUATION]) {
      lexer->result_symbol = LINE_CONTINUATION;
      return true;
    }
    return false;
  }
  if (!valid_symbols[NEWLINE]) {
    return false;
  }
  if (in_line_lambda(scanner)) {
    return finish_lambda(lexer, scanner, start);
  }
  lexer->result_symbol = NEWLINE;
  return true;
}

// A `(` that optional spaces and the word `Of` follow. The token is the `(`
// alone; the rest is read ahead to tell it from any other parenthesis.
static bool scan_open_paren_of(TSLexer *lexer) {
  consume(lexer);
  lexer->mark_end(lexer);
  for (;;) {
    skip_horizontal_space(lexer);
    if (lexer->lookahead == '_') {
      // ` _` line continuation between `(` and `Of`.
      consume(lexer);
      skip_horizontal_space(lexer);
      if (!is_line_break(lexer->lookahead)) {
        return false;
      }
      advance_line_break(lexer, false);
    } else if (is_line_break(lexer->lookahead)) {
      advance_line_break(lexer, false);
    } else {
      break;
    }
  }
  if ((lexer->lookahead | 0x20) != 'o') {
    return false;
  }
  consume(lexer);
  if ((lexer->lookahead | 0x20) != 'f') {
    return false;
  }
  consume(lexer);
  if (is_identifier_char(lexer->lookahead)) {
    return false;
  }
  lexer->result_symbol = OPEN_PAREN_OF;
  return true;
}

static inline bool is_double_quote(int32_t c) {
  return c == '"' || c == 0x201C || c == 0x201D || c == 0xFF02;
}

static inline bool is_open_interpolation_brace(int32_t c) {
  return c == '{' || c == 0xFF5B;
}

static inline bool is_close_interpolation_brace(int32_t c) {
  return c == '}' || c == 0xFF5D;
}

static inline bool is_interpolated_delimiter(int32_t c) {
  return is_double_quote(c) || is_open_interpolation_brace(c) || is_close_interpolation_brace(c);
}

static bool consume_interpolated_delimiter(TSLexer *lexer, int32_t first) {
  consume(lexer);
  int32_t second = lexer->lookahead;
  if (is_double_quote(first)) {
    return is_double_quote(second);
  }
  if (is_open_interpolation_brace(first)) {
    return is_open_interpolation_brace(second);
  }
  return is_close_interpolation_brace(second);
}

// Outside literals, U+200B separates VB tokens. Inside a literal it remains
// part of the line and prevents speculative recovery at a member closer.
static bool skip_literal_line_space(TSLexer *lexer) {
  while (is_horizontal_space(lexer->lookahead) && lexer->lookahead != 0x200B) {
    consume(lexer);
  }
  return lexer->lookahead != 0x200B;
}

// A member closer may have a comment or colon after its keyword.
static bool line_closes_member(TSLexer *lexer) {
  char word[WORD_MAX + 1];
  if (!skip_literal_line_space(lexer) || !read_word(lexer, word) || !word_is(word, "end") ||
      !skip_literal_line_space(lexer)) {
    return false;
  }
  if (!read_word(lexer, word) || !word_in(word, member_closers, MEMBER_CLOSER_COUNT) ||
      !skip_literal_line_space(lexer)) {
    return false;
  }
  int32_t c = lexer->lookahead;
  bool comment = is_comment_start(c);
  if (!(lexer->eof(lexer) || is_line_break(c) || comment || c == ':')) {
    if (!read_word(lexer, word) || !word_is(word, "rem")) {
      return false;
    }
    c = lexer->lookahead;
    if (!lexer->eof(lexer) && !is_line_break(c) &&
        (!is_horizontal_space(c) || c == 0x200B) && !is_comment_start(c)) {
      return false;
    }
  }
  // The answer rests on the whole of a multi-byte character.
  if (c > 0x7F) {
    consume(lexer);
  }
  return true;
}

static bool checkpoint_member_closer(TSLexer *lexer, bool has_content, TSLexerCheckpoint *end) {
  if (has_content) {
    lexer->get_checkpoint(lexer, end);
  }
  advance_line_break(lexer, false);
  if (!has_content) {
    lexer->get_checkpoint(lexer, end);
  }
  return line_closes_member(lexer);
}

// code-gauge-allow functionCognitiveComplexity -- The scan must distinguish paired delimiters and retain one recovery endpoint.
static bool scan_interpolated_text(TSLexer *lexer) {
  bool has_content = false;
  TSLexerCheckpoint recovery_end;
  enum TokenType recovery_symbol = ERROR_SENTINEL;
  for (;;) {
    int32_t c = lexer->lookahead;
    if (lexer->eof(lexer)) {
      if (recovery_symbol == ERROR_SENTINEL) {
        return false;
      }
      lexer->mark_end_at(lexer, &recovery_end);
      lexer->result_symbol = recovery_symbol;
      return true;
    }
    if (is_line_break(c)) {
      if (recovery_symbol != ERROR_SENTINEL) {
        advance_line_break(lexer, false);
      } else if (checkpoint_member_closer(lexer, has_content, &recovery_end)) {
        recovery_symbol = has_content ? INTERPOLATED_TEXT : NEWLINE;
      }
      has_content = true;
      continue;
    }
    if (is_interpolated_delimiter(c)) {
      lexer->mark_end(lexer);
      if (!consume_interpolated_delimiter(lexer, c)) {
        // The parser counts only the first byte of the character peeked at as
        // looked ahead. Reading past a multi-byte one makes an edit to its
        // later bytes invalidate this token.
        if (lexer->lookahead > 0x7F) {
          consume(lexer);
        }
        break;
      }
    }
    consume(lexer);
    has_content = true;
  }
  if (!has_content) {
    return false;
  }
  lexer->result_symbol = INTERPOLATED_TEXT;
  return true;
}

static bool scan_interpolation_format(TSLexer *lexer) {
  bool has_content = false;
  bool trailing_space = false;
  lexer->result_symbol = INTERPOLATION_FORMAT;
  while (!lexer->eof(lexer) && !is_line_break(lexer->lookahead)) {
    int32_t character = lexer->lookahead;
    if (is_interpolated_delimiter(character)) {
      lexer->mark_end(lexer);
      if (!consume_interpolated_delimiter(lexer, character)) {
        return has_content && !trailing_space;
      }
    }
    // Roslyn's interpolation format whitespace is tab, Unicode Zs, and U+200B.
    trailing_space = is_continuation_space(character);
    consume(lexer);
    has_content = true;
  }
  lexer->mark_end(lexer);
  return has_content && !trailing_space;
}

static void advance_xml_space(TSLexer *lexer, bool skipping) {
  while (is_xml_space(lexer->lookahead)) {
    lexer->advance(lexer, skipping);
  }
}

static inline bool is_xml_name_start(int32_t c) {
  return is_ascii_letter(c) || c == '_' ||
         (c > 0x7F && !is_horizontal_space(c) && !is_line_break(c));
}

static inline bool is_xml_name_char(int32_t c) {
  return (is_identifier_char(c) && c != 0x200B) || c == '-' || c == '.' || c == ':';
}

// The parser counts only the first byte of the character peeked at as looked
// ahead. A token that ends because of that character reads past it when it is
// a multi-byte one, so an edit to its later bytes invalidates the token.
static void mark_end_before(TSLexer *lexer) {
  lexer->mark_end(lexer);
  if (lexer->lookahead > 0x7F) {
    consume(lexer);
  }
}

// A name in a tag, with an optional `prefix:`.
static bool scan_xml_name(TSLexer *lexer) {
  advance_xml_space(lexer, true);
  if (!is_xml_name_start(lexer->lookahead)) {
    return false;
  }
  while (is_xml_name_char(lexer->lookahead)) {
    consume(lexer);
  }
  mark_end_before(lexer);
  lexer->result_symbol = XML_NAME;
  return true;
}

// `"..."` or `'...'`, quotes included.
static bool scan_xml_attribute_value(TSLexer *lexer) {
  advance_xml_space(lexer, true);
  int32_t quote = lexer->lookahead;
  if (quote != '"' && quote != '\'') {
    return false;
  }
  consume(lexer);
  while (lexer->lookahead != quote) {
    if (lexer->eof(lexer)) {
      return false;
    }
    consume(lexer);
  }
  consume(lexer);
  lexer->mark_end(lexer);
  lexer->result_symbol = XML_ATTRIBUTE_VALUE;
  return true;
}

static bool consume_cdata(TSLexer *lexer) {
  unsigned closing_brackets = 0;
  while (!lexer->eof(lexer)) {
    int32_t c = lexer->lookahead;
    consume(lexer);
    if (c == '>' && closing_brackets == 2) {
      return true;
    }
    closing_brackets = c == ']' ? (closing_brackets < 2 ? closing_brackets + 1 : 2) : 0;
  }
  return false;
}

static bool scan_xml_markup_text(TSLexer *lexer, enum TokenType symbol) {
  int32_t prefix = symbol == XML_COMMENT_TEXT ? '-' : '?';
  int32_t close = symbol == XML_COMMENT_TEXT ? '-' : '>';
  bool has_content = false;
  while (!lexer->eof(lexer)) {
    if (lexer->lookahead == prefix) {
      lexer->mark_end(lexer);
      consume(lexer);
      if (lexer->lookahead == close) {
        lexer->result_symbol = symbol;
        return has_content;
      }
    } else {
      consume(lexer);
    }
    has_content = true;
  }
  lexer->mark_end(lexer);
  lexer->result_symbol = symbol;
  return has_content;
}

// Consumes `expected`, returning false at the first character that differs.
static bool consume_word(TSLexer *lexer, const char *expected) {
  for (; *expected; expected++) {
    if (lexer->lookahead != *expected) {
      return false;
    }
    consume(lexer);
  }
  return true;
}

static bool scan_xml_declaration(TSLexer *lexer) {
  int32_t quote = 0;
  while (!lexer->eof(lexer) && lexer->lookahead != '<') {
    int32_t c = lexer->lookahead;
    consume(lexer);
    if (quote) {
      if (c == quote) quote = 0;
    } else if (c == '\'' || c == '"') {
      quote = c;
    } else if (c == '?' && lexer->lookahead == '>') {
      consume(lexer);
      lexer->mark_end(lexer);
      lexer->result_symbol = XML_DECLARATION;
      return true;
    }
  }
  return false;
}

// `<!-- -->`, `<![CDATA[ ]]>`, or `<? ?>`, after the `<`. A `<?xml ...?>`
// where a document literal can start is its declaration.
static bool scan_xml_markup(TSLexer *lexer, const bool *valid_symbols) {
  consume(lexer);
  enum TokenType symbol;
  if (lexer->lookahead == '?') {
    consume(lexer);
    lexer->mark_end(lexer);
    symbol = XML_PROCESSING_INSTRUCTION_START;
    if (valid_symbols[XML_DECLARATION] && consume_word(lexer, "xml") &&
        !is_xml_name_char(lexer->lookahead)) {
      return scan_xml_declaration(lexer);
    }
  } else if (lexer->lookahead == '!') {
    consume(lexer);
    if (lexer->lookahead == '-') {
      symbol = XML_COMMENT_START;
      if (!consume_word(lexer, "--")) {
        return false;
      }
    } else {
      symbol = XML_CDATA;
      if (!consume_word(lexer, "[CDATA[") || !consume_cdata(lexer)) {
        return false;
      }
    }
    lexer->mark_end(lexer);
  } else {
    return false;
  }
  if (!valid_symbols[symbol]) {
    return false;
  }
  lexer->result_symbol = symbol;
  return true;
}

static bool scan_block_end(TSLexer *lexer);

// Extend the XML text token over the lookahead if it is not a closing line.
static bool text_line_closes(TSLexer *lexer) {
  char word[WORD_MAX + 1];
  if (!skip_literal_line_space(lexer) || !is_identifier_char(lexer->lookahead)) {
    return false;
  }
  if (read_word(lexer, word) && word_is(word, "end") && skip_literal_line_space(lexer)) {
    if (read_word(lexer, word) && lexer->lookahead != 0x200B &&
        (word_in(word, block_closers, BLOCK_CLOSER_COUNT) ||
         word_in(word, member_closers, MEMBER_CLOSER_COUNT))) {
      return true;
    }
  }
  lexer->mark_end(lexer);
  return false;
}

// The content of an element between its tags: text up to the next `<`, or a
// comment, CDATA section, or processing instruction. Whitespace around text,
// and whitespace alone between tags, belongs to no token. Text that runs to
// the end of the file belongs to an unterminated literal and is declined.
//
// Text also stops before a closing line, whose `End` is offered as it is
// outside a literal: in a literal left open, or one a stray `<` opened, only
// the lines before that closing line are lost, and error recovery resumes at
// it.
static bool scan_xml_content(TSLexer *lexer, const bool *valid_symbols) {
  bool line_start = false;
  while (is_xml_space(lexer->lookahead)) {
    line_start = line_start || is_line_break(lexer->lookahead);
    skip(lexer);
  }
  if (lexer->eof(lexer)) {
    return false;
  }
  if (lexer->lookahead == '<') {
    return scan_xml_markup(lexer, valid_symbols);
  }
  if (!valid_symbols[XML_TEXT]) {
    return false;
  }
  if (line_start && (lexer->lookahead | 0x20) == 'e') {
    if (scan_block_end(lexer)) {
      return true;
    }
    // What it read, at least the `e`, is text.
    lexer->mark_end(lexer);
  }
  while (lexer->lookahead != '<') {
    if (lexer->eof(lexer)) {
      return false;
    }
    int32_t c = lexer->lookahead;
    consume(lexer);
    if (is_line_break(c)) {
      if (text_line_closes(lexer)) {
        break;
      }
    } else if (!is_xml_space(c)) {
      lexer->mark_end(lexer);
    }
  }
  lexer->result_symbol = XML_TEXT;
  return true;
}

// Whether a comment or processing instruction can follow a document literal's
// root element here.
static bool is_after_root(const bool *valid_symbols) {
  return valid_symbols[XML_MISC_FOLLOWS] && !valid_symbols[ERROR_SENTINEL];
}

static bool query_line_is_separated(TSLexer *lexer) {
  int32_t next = lexer->lookahead;
  if (is_line_break(next) || is_comment_start(next) || next == '#') {
    return true;
  }
  char word[WORD_MAX + 1];
  return (next | 0x20) == 'r' && read_word(lexer, word) && word_is(word, "rem");
}

static bool finish_explicit_continuation(TSLexer *lexer, Scanner *scanner, const bool *valid_symbols) {
  TSLexerCheckpoint before_break;
  lexer->get_checkpoint(lexer, &before_break);
  advance_line_break(lexer, false);
  lexer->mark_end(lexer);
  skip_horizontal_space(lexer);

  if (valid_symbols[QUERY_CLAUSE_FOLLOWS] && query_line_is_separated(lexer)) {
    // Keep the break visible so the next physical line can end the query.
    lexer->mark_end_at(lexer, &before_break);
  } else {
    bool false_so_far = scanner->false_so_far;
    note_directive(lexer, scanner, &false_so_far, NULL);
  }
  scanner->literal_ended = scanner->literal_ended || is_after_root(valid_symbols);
  lexer->result_symbol = LINE_CONTINUATION;
  return true;
}

static bool scan_comment_to_line_end(TSLexer *lexer) {
  advance_to_line_end(lexer, false);
  lexer->mark_end(lexer);
  lexer->result_symbol = COMMENT;
  return true;
}

// An empty token before the body of a single-line `Sub` lambda, which records whether that body is an `If`, unless a
// line continuation or a comment comes first.
static bool scan_lambda_start(TSLexer *lexer, Scanner *scanner, const bool *valid_symbols, bool may_continue_line) {
  char word[WORD_MAX + 1] = "";
  lexer->mark_end(lexer);
  if (!may_continue_line) {
    read_word(lexer, word);
  } else if (read_explicit_continuation_prefix(lexer)) {
    return finish_explicit_continuation(lexer, scanner, valid_symbols);
  }
  if (word_is(word, "rem")) {
    return scan_comment_to_line_end(lexer);
  }
  open_lambda(scanner, word_is(word, "if") ? LINE_IF_LAMBDA : LINE_LAMBDA);
  lexer->result_symbol = LAMBDA_START;
  return true;
}

// `REM` as a whole word starts a comment; `Remove` is an identifier.
static bool scan_rem_comment(TSLexer *lexer) {
  char word[WORD_MAX + 1];
  if (!read_word(lexer, word) || !word_is(word, "rem")) {
    return false;
  }
  if (is_identifier_char(lexer->lookahead)) {
    return false;
  }
  return scan_comment_to_line_end(lexer);
}

// The `End` of a closing line, when a block keyword follows it. Which token it
// is depends on that keyword alone, whether or not the parser accepts it here.
static bool scan_block_end(TSLexer *lexer) {
  char word[WORD_MAX + 1];
  if (!read_word(lexer, word) || !word_is(word, "end")) {
    return false;
  }
  lexer->mark_end(lexer);
  skip_horizontal_space(lexer);
  if (!read_word(lexer, word)) {
    return false;
  }
  if (word_in(word, block_closers, BLOCK_CLOSER_COUNT)) {
    lexer->result_symbol = BLOCK_END;
    return true;
  }
  if (word_in(word, member_closers, MEMBER_CLOSER_COUNT)) {
    lexer->result_symbol = MEMBER_END;
    return true;
  }
  return false;
}

// A `#` line. When it opens a branch that is not parsed, the lines of that
// branch are read ahead, and when they hold code and have an end the next token
// is that branch.
static bool scan_directive(TSLexer *lexer, Scanner *scanner) {
  consume(lexer);
  skip_horizontal_space(lexer);
  if (!is_ascii_letter(lexer->lookahead)) {
    return false;
  }
  char word[WORD_MAX + 1];
  read_directive_word(lexer, word);
  Branch branch = read_directive_rest(lexer, word, &scanner->false_so_far);
  lexer->mark_end(lexer);
  lexer->result_symbol = PREPROCESSOR_DIRECTIVE;
  if (branch != PARSED_BRANCH && is_line_break(lexer->lookahead)) {
    advance_line_break(lexer, false);
    BranchEnd end = read_inactive_branch(lexer, branch, false, NULL);
    if (end.closed && end.content) {
      scanner->inactive_branch_follows = branch;
    }
    if (end.later) {
      scanner->false_so_far = true;
    }
  }
  return true;
}

// A branch that is not parsed, from the first line of it that holds more than
// whitespace to the last one before the directive that ends it. A condition is
// not evaluated unless it is literally false, so otherwise the first branch of
// an `#If` is parsed and the later ones are not, and code that repeats a
// declaration's opening line in each branch parses as one declaration.
static bool scan_inactive_branch(TSLexer *lexer, Branch branch) {
  while (is_horizontal_space(lexer->lookahead) || is_line_break(lexer->lookahead)) {
    skip(lexer);
  }
  BranchEnd end = read_inactive_branch(lexer, branch, true, NULL);
  if (!end.closed || !end.content) {
    return false;
  }
  lexer->result_symbol = INACTIVE_PREPROCESSOR_BRANCH;
  return true;
}

static bool scan_zero_width_space(TSLexer *lexer, Scanner *scanner, const bool *valid_symbols,
                                  bool continuation_space, bool line_start) {
  if (!valid_symbols[ZERO_WIDTH_SPACE]) {
    return false;
  }
  do {
    continuation_space = continuation_space && is_continuation_space(lexer->lookahead);
    consume(lexer);
  } while (is_horizontal_space(lexer->lookahead));
  lexer->mark_end(lexer);
  if (lexer->lookahead == '_' && valid_symbols[LINE_CONTINUATION] && continuation_space &&
      read_explicit_continuation_prefix(lexer)) {
    return finish_explicit_continuation(lexer, scanner, valid_symbols);
  }
  scanner->directive_follows = line_start;
  scanner->literal_ended = scanner->literal_ended || is_after_root(valid_symbols);
  lexer->result_symbol = ZERO_WIDTH_SPACE;
  return true;
}

// Moves past the space, line breaks, and line continuations between two tokens of a query.
static void skip_query_space(TSLexer *lexer) {
  for (;;) {
    if (is_horizontal_space(lexer->lookahead) || is_line_break(lexer->lookahead)) {
      consume(lexer);
    } else if (lexer->lookahead != '_' || !read_explicit_continuation_prefix(lexer)) {
      return;
    }
  }
}

// `From` or `Aggregate` when a range variable, `<name> In` or `<name> As`, follows it.
static bool scan_query_start(TSLexer *lexer) {
  char word[WORD_MAX + 1];
  if (!read_word(lexer, word)) {
    return false;
  }
  if (word_is(word, "from")) {
    lexer->result_symbol = QUERY_FROM;
  } else if (word_is(word, "aggregate")) {
    lexer->result_symbol = QUERY_AGGREGATE;
  } else {
    return false;
  }
  lexer->mark_end(lexer);
  skip_query_space(lexer);
  bool escaped = lexer->lookahead == '[';
  if (escaped) {
    consume(lexer);
  }
  if (!is_identifier_char(lexer->lookahead)) {
    return false;
  }
  while (is_identifier_char(lexer->lookahead)) {
    consume(lexer);
  }
  int32_t c = lexer->lookahead;
  if (escaped ? c == ']' : c == '$' || c == '%' || c == '&' || c == '#' || c == '@' || c == '!') {
    consume(lexer);
  }
  skip_query_space(lexer);
  return read_word(lexer, word) && (word_is(word, "in") || word_is(word, "as"));
}

static bool scan_token(void *payload, TSLexer *lexer, const bool *valid_symbols) {
  Scanner *scanner = payload;
  bool error_recovery = valid_symbols[ERROR_SENTINEL];
  // Applies to this token only; the state is saved only when one is found.
  bool directive_follows = scanner->directive_follows;
  scanner->directive_follows = false;
  Branch inactive_branch_follows = scanner->inactive_branch_follows;
  scanner->inactive_branch_follows = PARSED_BRANCH;

  if (inactive_branch_follows != PARSED_BRANCH && valid_symbols[INACTIVE_PREPROCESSOR_BRANCH]) {
    return scan_inactive_branch(lexer, inactive_branch_follows);
  }

  // Inside `$"..."` every character is text, so nothing is skipped first.
  if (valid_symbols[INTERPOLATED_TEXT] && !error_recovery) {
    return scan_interpolated_text(lexer);
  }
  if (valid_symbols[INTERPOLATION_FORMAT] && !error_recovery) {
    return scan_interpolation_format(lexer);
  }
  // Inside an XML literal the generated lexer would read `'` as a comment, so
  // the scanner answers for every XML position.
  if (!error_recovery) {
    if (valid_symbols[XML_COMMENT_TEXT]) {
      return scan_xml_markup_text(lexer, XML_COMMENT_TEXT);
    }
    if (valid_symbols[XML_INSTRUCTION_TEXT]) {
      return scan_xml_markup_text(lexer, XML_INSTRUCTION_TEXT);
    }
    if (valid_symbols[XML_TEXT]) {
      return scan_xml_content(lexer, valid_symbols);
    }
    if (valid_symbols[XML_ATTRIBUTE_VALUE]) {
      return scan_xml_attribute_value(lexer);
    }
    if (valid_symbols[XML_NAME]) {
      return scan_xml_name(lexer);
    }
  }

  bool lambda_may_end = valid_symbols[NEWLINE] && !error_recovery && in_line_lambda(scanner);
  TSLexerCheckpoint start;
  if (lambda_may_end) {
    lexer->get_checkpoint(lexer, &start);
  }
  bool newline_valid = valid_symbols[NEWLINE] || valid_symbols[ACCESSOR_NEWLINE] || valid_symbols[LAMBDA_NEWLINE];
  // Whether only whitespace lies between the start of the line and the
  // current position: known once a line break is skipped or when the previous
  // token noted a directive, and otherwise (at the start of the file) worked
  // out from the column, which is only asked for at a `#` because
  // `get_column` rescans the line.
  bool skipped_line_break = false;
  uint32_t skipped_spaces = 0;
  bool continuation_space = true;
  bool xml_space = true;

  for (;;) {
    int32_t c = lexer->lookahead;
    if (c == 0x200B) {
      return scan_zero_width_space(lexer, scanner, valid_symbols, continuation_space,
          skipped_line_break || directive_follows || lexer->get_column(lexer) == skipped_spaces);
    }
    if (is_horizontal_space(c)) {
      xml_space = xml_space && is_xml_space(c);
      continuation_space = continuation_space && is_continuation_space(c);
      skip(lexer);
      skipped_spaces++;
    } else if (is_line_break(c)) {
      xml_space = xml_space && is_xml_space(c);
      if (newline_valid || error_recovery) {
        return scan_line_break(lexer, scanner, valid_symbols, error_recovery, xml_space, &start);
      }
      advance_line_break(lexer, true);
      skipped_line_break = true;
      skipped_spaces = 0;
      continuation_space = true;
    } else {
      break;
    }
  }

  if (lambda_may_end && may_end_lambda(lexer)) {
    return scan_lambda_end(lexer, scanner, &start);
  }

  if (lexer->eof(lexer)) {
    if (valid_symbols[NEWLINE] && !error_recovery) {
      lexer->mark_end(lexer);
      lexer->result_symbol = NEWLINE;
      return true;
    }
    return false;
  }

  int32_t c = lexer->lookahead;
  // Where a statement can end, the line break before a line that ends a literal
  // is what ends it; elsewhere the comment or `#` line has to record that.
  bool ends_literal = is_after_root(valid_symbols) && !newline_valid;

  if (c == '#' && valid_symbols[PREPROCESSOR_DIRECTIVE] &&
      (skipped_line_break || directive_follows ||
       lexer->get_column(lexer) == skipped_spaces)) {
    scanner->literal_ended = scanner->literal_ended || ends_literal;
    return scan_directive(lexer, scanner);
  }

  if (is_comment_start(c) && valid_symbols[COMMENT]) {
    scanner->literal_ended = scanner->literal_ended || ends_literal;
    return scan_comment_to_line_end(lexer);
  }

  bool may_continue_line = c == '_' && valid_symbols[LINE_CONTINUATION] && skipped_spaces > 0 && continuation_space;
  if (valid_symbols[LAMBDA_START] && !error_recovery) {
    return scan_lambda_start(lexer, scanner, valid_symbols, may_continue_line);
  }

  if (may_continue_line) {
    return read_explicit_continuation_prefix(lexer) &&
        finish_explicit_continuation(lexer, scanner, valid_symbols);
  }

  if ((c | 0x20) == 'r' && valid_symbols[COMMENT]) {
    // Kept only if a comment is found: a declined token saves no state.
    scanner->literal_ended = scanner->literal_ended || ends_literal;
    return scan_rem_comment(lexer);
  }

  // At the start of a line a closing line is one even where nothing can close,
  // as after an unclosed parenthesis: `End` is reserved, so it is no name.
  if ((c | 0x20) == 'e' &&
      (skipped_line_break || valid_symbols[BLOCK_END] || valid_symbols[MEMBER_END])) {
    return scan_block_end(lexer);
  }

  // A comment, CDATA section, processing instruction, or declaration where an
  // expression can start. Any other `<` is left to the generated lexer.
  if (c == '<' && valid_symbols[XML_COMMENT_START] && !error_recovery &&
      !(is_after_root(valid_symbols) && (scanner->literal_ended || !xml_space))) {
    return scan_xml_markup(lexer, valid_symbols);
  }

  if (lexer->lookahead == '(' && valid_symbols[OPEN_PAREN_OF]) {
    return scan_open_paren_of(lexer);
  }

  if (((c | 0x20) == 'f' || (c | 0x20) == 'a') && (valid_symbols[QUERY_FROM] || valid_symbols[QUERY_AGGREGATE])) {
    return scan_query_start(lexer);
  }

  return false;
}

bool tree_sitter_vbnet_external_scanner_scan(void *payload, TSLexer *lexer,
                                             const bool *valid_symbols) {
  Scanner *scanner = payload;
  bool found = scan_token(payload, lexer, valid_symbols);
  // A token read anywhere but after a root leaves any earlier literal behind.
  if (found && !is_after_root(valid_symbols)) {
    scanner->literal_ended = false;
  }
  if (found && lexer->result_symbol == MEMBER_END) {
    // The `End` of a multi-line lambda closes its entry. That of any other member drops the entries of lambdas that an
    // error left open.
    scanner->lambdas = innermost_lambda(scanner) == BLOCK_LAMBDA ? scanner->lambdas >> LAMBDA_BITS : 0;
  }
  return found;
}
