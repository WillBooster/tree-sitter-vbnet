# @willbooster/tree-sitter-vbnet

[![npm version](https://img.shields.io/npm/v/@willbooster/tree-sitter-vbnet.svg)](https://www.npmjs.com/package/@willbooster/tree-sitter-vbnet)
[![license](https://img.shields.io/npm/l/@willbooster/tree-sitter-vbnet.svg)](https://www.npmjs.com/package/@willbooster/tree-sitter-vbnet)
[![Test](https://github.com/WillBooster/tree-sitter-vbnet/actions/workflows/test.yml/badge.svg)](https://github.com/WillBooster/tree-sitter-vbnet/actions/workflows/test.yml)
[![Test rust](https://github.com/WillBooster/tree-sitter-vbnet/actions/workflows/test-rust.yml/badge.svg)](https://github.com/WillBooster/tree-sitter-vbnet/actions/workflows/test-rust.yml)
[![semantic-release](https://img.shields.io/badge/%20%20%F0%9F%93%A6%F0%9F%9A%80-semantic--release-e10079.svg)](https://github.com/semantic-release/semantic-release)
[![wbfy](https://img.shields.io/badge/wbfy-22.10.1-1e90ff.svg)](https://github.com/WillBooster/shared/tree/main/packages/wbfy)
[![crates.io](https://img.shields.io/crates/v/willbooster-tree-sitter-vbnet.svg)](https://crates.io/crates/willbooster-tree-sitter-vbnet)

Visual Basic .NET grammar for [tree-sitter](https://github.com/tree-sitter/tree-sitter), forked from
[alfpricot/tree-sitter-vbnet](https://github.com/alfpricot/tree-sitter-vbnet). We are grateful
to its authors and contributors. This is not an official release of that project.

This fork builds on the grammar of upstream's version 1.0.0 and generates the parser with the
[WillBooster/tree-sitter](https://github.com/WillBooster/tree-sitter) generator. The parser carries ABI `0x57420015`,
which upstream's tree-sitter runtimes reject, and is compatible with the WillBooster/tree-sitter runtime,
versions 33.4.0 through 33.x (tested with 33.4.0).

The grammar follows VB's line rules the way the compiler does: a line break ends a statement only where a statement
can end, so implicit line continuation, blank lines, and comment lines anywhere in a block parse without special cases.
Keywords match in any letter case and are reserved only where the language uses them, so `x.Select`,
`Dim text As String`, and `formX = 1` are ordinary identifiers.

## Support Scope

This fork maintains only full parsing of open-source code, optimized for binary size and parse speed. The goal is a
correct tree, in linear time, for the open-source files that `script/parse-examples` pins. Syntax that none of those
files contains is out of scope and may yield `ERROR` or `MISSING` nodes or an incorrect tree; to get it supported, open
an issue that cites open-source code using it (repository, commit, path, and line). Any input parses without crashing or
failing to terminate. Invalid input may parse without `ERROR` or `MISSING` nodes. Incremental parsing is not supported,
and no queries (highlights, locals, injections, tags) are shipped. Node types, field names, and the trees that error
recovery produces may change; such changes are released as new major versions.

## What it parses

- **Files**: `Option`, `Imports` (including aliases), assembly and module attributes, namespaces, a BOM, CRLF or LF line endings, and no line break at the end of the file.
- **Types**: classes, modules, structures, interfaces, and enums, nested in each other; `Inherits` and `Implements` on their own lines or after `:`; generic type parameters with variance and constraints; delegates.
- **Members**: fields (including `WithEvents`, `Const`, and array bounds), methods with `Handles` and `Implements` clauses, constructors, operators, auto-implemented and full properties with accessor modifiers, `MustOverride` members, events and `Custom Event` with its three accessors, and `Declare` statements.
- **Statements**: local declarations (`As New`, `With {...}`, `From {...}`, array bounds, nullable names), assignments and compound assignments, calls with or without `Call`, multi-line and single-line `If`, `Select Case` (`Case Is`, ranges, `Case Else`), `For`, `For Each` (including one `Next k, j, i` closing nested loops), `While`, `Do ... Loop`, `Try`/`Catch ... When`/`Finally`, `Using`, `With`, `SyncLock`, `Exit`, `Continue`, `Return`, `Throw`, `GoTo` and labels, `On Error`, `Resume`, `End`, `Stop`, `Erase`, `ReDim Preserve`, `AddHandler`, `RemoveHandler`, `RaiseEvent`, and `Yield`.
- **Expressions**: VB's operator precedence, `TypeOf ... Is`, `Is`/`IsNot`/`Like`, `CType`/`DirectCast`/`TryCast` and the `CInt`-style conversions, `If(...)` with two or three arguments, `GetType`, `NameOf`, `AddressOf`, `Await`, object, array, anonymous-type, and collection creation, `?.` and `?(...)`, `!` dictionary access, the `.Name` form inside `With`, named and omitted arguments, tuples and tuple types, single-line and multi-line lambdas, interpolated strings with alignment and format, and every literal form (hex, octal, and binary integers with type suffixes, floating point, characters, dates, and doubled quotes).
- **XML**: XML literals with attributes in either quote style, nested elements, text, `<%= ... %>` embedded expressions (including computed element and attribute names), comments, CDATA sections, processing instructions, and `</>`; document literals that open with `<?xml ...?>`; a comment, CDATA section, or processing instruction as an expression of its own; `Imports <xmlns:...>`; and the axis properties `x.<child>`, `x...<descendant>`, `x.@attribute`, and `x.@<attribute>`.
- **Queries**: `From`, `Where`, `Select`, `Order By`, `Group ... By ... Into`, `Join ... On ... Equals`, `Group Join`, `Let`, `Distinct`, `Skip`/`Take` (with `While`), and `Aggregate`, on one line or split across lines.
- **Comments and preprocessor lines**: `'`, typographic quotes, and `REM` comments wherever they occur, and every `#` directive (`#If`, `#Region`, `#Const`, ...) as a `preprocessor_directive` node, including outside a method. A branch under a condition that is literally `False` or `0` is skipped, as an `inactive_preprocessor_branch` node when it is not empty, and the first branch after it that is not literally false is parsed instead. Once a branch is parsed, the lines after the next `#ElseIf` or `#Else`, up to the `#End If`, are one `inactive_preprocessor_branch` node, which holds any later `#ElseIf` or `#Else` line of that `#If` and the directives nested in it. See [Choosing a branch](#choosing-a-branch) to parse another one.

An embedded expression whose last name or number touches `%>` (`<%= x%>`) is an error, as it is to the VB compiler: the `%` is that name's type character, so write `<%= x %>`. A document literal takes the comments and processing instructions after its root element, on the root's line or on the lines that follow, up to a line holding anything else, a `'` comment and a `#` line included. No condition is evaluated apart from a literal `False` or `0`, so otherwise the first branch of an `#If` is parsed, even one such as `#If UNDONE` that your build never defines. Code that repeats a declaration's opening line in each branch parses, while code in a branch that is not parsed has no tree of its own. A branch is parsed when the directive line that would end it is missing.

Multiline interpolated text, XML comments, and XML processing instructions can include Visual Basic member-closing lines as literal content.

## Choosing a branch

The parser does not know which symbols your build defines. To parse a particular branch, give tree-sitter the ranges to
read, leaving out the other branches and the `#If`, `#ElseIf`, `#Else`, and `#End If` lines around them:

```js
// Keep every line except the ones listed, counted from zero.
function without(source, skipped) {
  const ranges = [];
  let startIndex = 0;
  for (const [row, line] of source.split(/(?<=\n)/).entries()) {
    const endIndex = startIndex + line.length;
    if (!skipped.has(row)) {
      const startPosition = { row, column: 0 };
      const endPosition = { row: row + 1, column: 0 };
      ranges.push({ startIndex, endIndex, startPosition, endPosition });
    }
    startIndex = endIndex;
  }
  return ranges;
}

const source = '#If A Then\nImports X\n#Else\nImports Y\n#End If\n';
const tree = parser.parse(source, { includedRanges: without(source, new Set([0, 1, 2, 4])) });
```

## Example

```vb
Public Class Account
    Inherits BaseAccount

    Public Function Deposit(amount As Decimal) As Boolean
        If amount <= 0 Then Return False
        balance += amount
        Return True
    End Function
End Class
```

```
(source_file
  (class_block
    modifiers: (modifiers (modifier))
    name: (identifier)
    (inherits_statement (identifier))
    (method_declaration
      modifiers: (modifiers (modifier))
      name: (identifier)
      parameters: (parameter_list (parameter name: (identifier) type: (primitive_type)))
      return_type: (primitive_type)
      body: (block
        (single_line_if_statement
          condition: (binary_expression left: (identifier) right: (integer_literal))
          body: (block (return_statement (boolean_literal))))
        (assignment_statement left: (identifier) right: (identifier))
        (return_statement (boolean_literal))))))
```

## Usage

The npm package ships `tree-sitter-vbnet.wasm` for
[@willbooster/web-tree-sitter](https://www.npmjs.com/package/@willbooster/web-tree-sitter/v/33.4.0), which runs in Node.js, Bun,
browsers, and Cloudflare Workers.
The parser uses WillBooster ABI `0x57420015`, which upstream Tree-sitter runtimes and pre-`33.4.0` WillBooster runtimes reject.
Require `@willbooster/web-tree-sitter` 33.4.0 through 33.x. The package tests use 33.4.0.
Install the runtime alongside the grammar when using the Wasm parser; it remains an optional peer for consumers that only use the grammar source.

In Node.js and Bun, load it from the package:

```js
import { fileURLToPath } from 'node:url';

import { Language, Parser } from '@willbooster/web-tree-sitter';

await Parser.init();
const parser = new Parser();
const wasmPath = fileURLToPath(import.meta.resolve('@willbooster/tree-sitter-vbnet/tree-sitter-vbnet.wasm'));
parser.setLanguage(await Language.load(wasmPath));
const tree = parser.parse('Module M\nEnd Module\n');
```

In browsers, serve both `.wasm` files and load them by URL. With Vite:

```js
import vbnetUrl from '@willbooster/tree-sitter-vbnet/tree-sitter-vbnet.wasm?url';
import { Language, Parser } from '@willbooster/web-tree-sitter';
import runtimeUrl from '@willbooster/web-tree-sitter/web-tree-sitter.wasm?url';

await Parser.init({ locateFile: () => runtimeUrl });
const parser = new Parser();
parser.setLanguage(await Language.load(vbnetUrl));
```

In Cloudflare Workers, which do not allow compiling Wasm at run time, import both `.wasm` files as modules (Wrangler
compiles them at build time) and pass them to `Parser.init` and `Language.load`. This works with and without the
`nodejs_compat` flag:

```js
import vbnet from '@willbooster/tree-sitter-vbnet/tree-sitter-vbnet.wasm';
import { Language, Parser } from '@willbooster/web-tree-sitter';
import runtime from '@willbooster/web-tree-sitter/web-tree-sitter.wasm';

await Parser.init({ wasmModule: runtime });
const parser = new Parser();
parser.setLanguage(await Language.load(vbnet));
```

The package also ships the node types in `src/node-types.json`.
When extending the source grammar, use `grammar.js`, the modules under `grammar/`, and the files under `src/` from the same repository release tag.
Their external tokens and serialized scanner state must match.

In Rust, depend on the [crate](https://crates.io/crates/willbooster-tree-sitter-vbnet) and on
[willbooster-tree-sitter](https://crates.io/crates/willbooster-tree-sitter/33.4.0), the full-parse runtime this package is tested and
fuzzed with.
ABI `0x57420015` rejects upstream's `tree-sitter` crate and pre-`33.4.0` WillBooster runtimes.
Require `willbooster-tree-sitter` 33.4.0 through 33.x:

```sh
cargo add willbooster-tree-sitter@33.4.0 --rename tree-sitter
cargo add willbooster-tree-sitter-vbnet --rename tree-sitter-vbnet
```

```rust
let mut parser = tree_sitter::Parser::new();
parser.set_language(&tree_sitter_vbnet::LANGUAGE.into())?;
```

### Native release optimization

Native Rust release builds (optimization level 2 or 3) on macOS and Linux use Clang with the bundled profile to optimize
the grammar with `-Os` when the matching `llvm-profdata` tool is available. Set
`TREE_SITTER_NATIVE_PGO=1` to require the optimization, or `TREE_SITTER_NATIVE_PGO=0` to disable it. Debug builds,
cross-compilation, Wasm targets, custom CFLAGS, and explicitly selected non-Clang compilers retain the standard build.
`LLVM_PROFDATA` can specify the matching profile converter.

To refresh the profile, run `script/train-native-pgo <runtime-checkout> <language> <input-file>...` with a
WillBooster/tree-sitter checkout containing the native PGO trainer. Use language symbol suffixes `vbnet`.
Train on representative input and evaluate performance on separate files.

## Development

```sh
mise install
bun install --frozen-lockfile
bun playwright install chromium
bun run build/ci
bun run verify
bun run test
cargo test
```

- [Parser generation and validation](docs/development.md): read before changing grammar inputs, runtime versions, or examples.

## References

- [Visual Basic language specification](https://learn.microsoft.com/en-us/dotnet/visual-basic/reference/language-specification/)
- [Roslyn Visual Basic syntax definition](https://github.com/dotnet/roslyn/blob/main/src/Compilers/VisualBasic/Portable/Syntax/Syntax.xml)

## License

MIT. See [LICENSE](LICENSE); [NOTICE](NOTICE) credits the sources of the tracked example files.
