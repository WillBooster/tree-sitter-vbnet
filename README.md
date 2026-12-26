# @willbooster/tree-sitter-vbnet

[![npm version](https://img.shields.io/npm/v/@willbooster/tree-sitter-vbnet.svg)](https://www.npmjs.com/package/@willbooster/tree-sitter-vbnet)
[![license](https://img.shields.io/npm/l/@willbooster/tree-sitter-vbnet.svg)](https://www.npmjs.com/package/@willbooster/tree-sitter-vbnet)
[![Test](https://github.com/WillBooster/tree-sitter-vbnet/actions/workflows/test.yml/badge.svg)](https://github.com/WillBooster/tree-sitter-vbnet/actions/workflows/test.yml)
[![Test rust](https://github.com/WillBooster/tree-sitter-vbnet/actions/workflows/test-rust.yml/badge.svg)](https://github.com/WillBooster/tree-sitter-vbnet/actions/workflows/test-rust.yml)
[![semantic-release](https://img.shields.io/badge/%20%20%F0%9F%93%A6%F0%9F%9A%80-semantic--release-e10079.svg)](https://github.com/semantic-release/semantic-release)
[![wbfy](https://img.shields.io/badge/wbfy-22.13.0-1e90ff.svg)](https://github.com/WillBooster/shared/tree/main/packages/wbfy)
[![crates.io](https://img.shields.io/crates/v/willbooster-tree-sitter-vbnet.svg)](https://crates.io/crates/willbooster-tree-sitter-vbnet)

Visual Basic .NET grammar for [tree-sitter](https://github.com/tree-sitter/tree-sitter), forked from
[alfpricot/tree-sitter-vbnet](https://github.com/alfpricot/tree-sitter-vbnet). We are grateful
to its authors and contributors. This is not an official release of that project.

This fork builds on the grammar of upstream's version 1.0.0 and generates the parser with the
[WillBooster/tree-sitter](https://github.com/WillBooster/tree-sitter) generator. The parser carries ABI `0x57420015`,
which upstream's tree-sitter runtimes reject, and is compatible with the WillBooster/tree-sitter runtime,
versions 34.1.0 through 34.x, 36.0.3 through 36.x, 38.x, 52.0.2 through 52.x, 53.x, or 54.x (tested with 54.0.0).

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
- **Comments and preprocessor lines**: `'`, typographic quotes, and `REM` comments wherever they occur, and every `#` directive (`#If`, `#Region`, `#Const`, ...) as a `preprocessor_directive` node, including outside a method. A branch under a condition that is literally `False` or `0` is skipped, as an `inactive_preprocessor_branch` node when it is not empty, and the first branch after it that is not literally false is parsed instead. Once a branch is parsed, the lines after the next `#ElseIf` or `#Else`, up to the `#End If`, are one `inactive_preprocessor_branch` node, which holds any later `#ElseIf` or `#Else` line of that `#If` and the directives nested in it. See [Selecting a build configuration](#selecting-a-build-configuration) to parse another one.

An embedded expression whose last name or number touches `%>` (`<%= x%>`) is an error, as it is to the VB compiler: the `%` is that name's type character, so write `<%= x %>`. A document literal takes the comments and processing instructions after its root element, on the root's line or on the lines that follow, up to a line holding anything else, a `'` comment and a `#` line included. No condition is evaluated apart from a literal `False` or `0`, so otherwise the first branch of an `#If` is parsed, even one such as `#If UNDONE` that your build never defines. Code that repeats a declaration's opening line in each branch parses, while code in a branch that is not parsed has no tree of its own. A branch that is not parsed runs to the end of the file when the directive line that would end it is missing.

Multiline interpolated text, XML comments, and XML processing instructions can include Visual Basic member-closing lines as literal content.

## Selecting a build configuration

The parser alone does not know which constants your build defines. The `configuration` module evaluates `#Const`,
`#If`, `#ElseIf` (or `#Else If`), `#Else`, and `#End If` for one build and returns a view of the source whose other
branches and conditional directives are masked with spaces. Line terminators (CR, LF, CRLF, NEL, LS, and PS) stay in
place, so every node keeps its byte position in the original file. In Rust, pass the view directly to the parser:

```rust
use tree_sitter_vbnet::configuration::select;

let written = select(source, None)?;
let empty = select(source, Some(&[]))?;
let debug = select(source, Some(&["DEBUG", "TRACE=True", "CONFIG=\"Debug\"", "LEVEL=2"]))?;
let tree = parser.parse(&debug.view).unwrap();
let lines = debug.view.line_index();
let node = tree.root_node();
let original = &debug.view.source()[node.byte_range()];
let start = lines.point(node.start_byte()).unwrap();
```

With no configuration (`None`), `written.view.code()` returns the entire source, with no exclusions, branches,
definitions, or symbols. Use this view to inspect syntax and round-trip the file. `Some(&[])` selects a build that
defines no constants, which differs from leaving the configuration unspecified. In Rust,
`configuration::project(source, definitions)` is shorthand for `select(source, Some(definitions))`.

Each definition is `NAME` or `NAME=VALUE`, one entry of `vbc -define:` or of a project's `DefineConstants`. A name
without a value is `True`. A value is a constant expression in Visual Basic syntax, such as `False`, `-1`, `16.9`, or
`"Debug"`, and can read earlier definitions; a later definition of a name replaces an earlier one. Constants that the
compiler or MSBuild predefine, such as `VBC_VER`, `TARGET`, `CONFIG`, or `_MyType`, are not implied: pass them to
select a build that reads them. `external_symbols` lists the names that the selected build read from the definitions,
including undefined ones, before an active `#Const` replaced them; `tested_symbols` also includes names that `#Const`
defined in the file. Names ignore letter case and character width. `tested_symbols` reports each name in the spelling
first read from the source; `external_symbols` reports it in the configured spelling, or else in the spelling first read.

The selector follows the Visual Basic rules for conditional compilation: an undefined name is `Nothing`, and a `#Const`
in an active region applies to the lines after it. Conditions can use Boolean, integral, `Double`, `Char`, and `String`
values, `Nothing`, parentheses, `Not`, `And`, `Or`, `Xor`, `AndAlso`, `OrElse`, comparisons, arithmetic, shifts, `&`,
`If(...)`, `CType`, `DirectCast`, and the `CBool`-style conversions. A directive continues onto the next line after
` _`, and a `'` or `REM` comment ends it. To avoid selecting the wrong branch, selection fails instead of guessing when an
evaluated expression uses `Single`, `Decimal`, or `Date` values, converts a number or Boolean to or from a string, overflows,
divides by zero, or holds a string longer than 1024 bytes. It also fails on an unmatched group, `#EndIf`, or a string literal still open at the end of the file.
A `#` line inside a string literal that spans lines is text, but a `#` line inside an XML literal is read as a directive.

Each entry in `branches` identifies the first branch of its group by index, its directive (excluding the final line
terminator), its condition (absent for `#Else`), its body, and whether the build selects it. The body stops at the next
alternative or closing directive, and nested bodies overlap their parents. Before compiling a selected build, copy each
range in `definitions` (the active `#Const` directives) from the original source back into a copy of the masked code.

The npm package includes an optional WebAssembly module built from the same Rust selector. In a browser, serve its Wasm
next to the JavaScript module or supply its URL to the initializer. In Node.js, initialize it with the bytes:

```js
import { readFile } from 'node:fs/promises';

import { initSync, project } from '@willbooster/tree-sitter-vbnet/configuration/index.js';

const url = import.meta.resolve('@willbooster/tree-sitter-vbnet/configuration/index_bg.wasm');
initSync({ module: await readFile(new URL(url)) });
const written = project(source);
const empty = project(source, []);
const debug = project(source, ['DEBUG', 'CONFIG="Debug"']);
const tree = parser.parse(debug.code);
const startByte = debug.byteOffsets[tree.rootNode.startIndex];
```

In JavaScript, `written.excluded` is `undefined`. Web Tree-sitter uses UTF-16 indices; use `byteOffsets` for both
endpoints before slicing UTF-8 bytes. All ranges are half-open offsets in the original UTF-8 text. `lineStarts` and
Rust's `line_index()` count CRLF as one break and recognize CR, LF, NEL, LS, and PS; parser rows count only LF.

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
[@willbooster/web-tree-sitter](https://www.npmjs.com/package/@willbooster/web-tree-sitter/v/54.0.0), which runs in Node.js, Bun,
browsers, and Cloudflare Workers.
The parser uses WillBooster ABI `0x57420015`, which upstream Tree-sitter runtimes and pre-`33.4.0` WillBooster runtimes reject.
Require `@willbooster/web-tree-sitter` 34.1.0 through 34.x, 36.0.3 through 36.x, 38.x, 52.0.2 through 52.x, 53.x, or 54.x. The package tests use 54.0.0.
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
[willbooster-tree-sitter](https://crates.io/crates/willbooster-tree-sitter/54.0.0), the full-parse runtime this package is tested and
fuzzed with.
ABI `0x57420015` rejects upstream's `tree-sitter` crate and pre-`33.4.0` WillBooster runtimes.
The configuration API exposes `SourceView` from `willbooster-tree-sitter` 54.x. Use the same version in your application.

```sh
cargo add willbooster-tree-sitter@54.0.0 --rename tree-sitter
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
