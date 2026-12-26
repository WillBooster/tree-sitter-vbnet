# Parser generation and validation

## Regenerate the parser

Use `script/tree-sitter` for CLI commands so generation and native parsing match the runtime locked in `Cargo.lock`.
Keep the Web runtime in `package.json` at the same version; `test/unit/runtimeVersion.test.ts` checks this contract.
The first CLI invocation downloads a matching release binary or builds it with Cargo; the source build needs the CMake pinned in `mise.toml`.

The grammar is split into `grammar.js` and the rule modules under `grammar/`, which are ES modules (`package.json` sets `"type": "module"`).
After changing the runtime version, grammar, scanner, or `tree-sitter.json`, run `bun run build/ci` and commit the generated `src/` files.

When updating the generator, check the ABI in `src/parser.c` against the minimum supported runtimes.
Use a separate Cargo project with a path dependency on this grammar and an exact dependency on the minimum
`willbooster-tree-sitter` release. Load the language and parse a configuration's `SourceView`.
Also load the generated Wasm with the minimum `@willbooster/web-tree-sitter` peer.
When the ABI changes, set both minimums to the first compatible releases and update the Rust ABI assertion.
Update the `wasm-bindgen` target dev dependency and the CLI in `mise.toml` together.
Check that `Cargo.lock` selects the CLI version before building the configuration module.

## Refresh example results

Run `script/parse-examples` after changing the grammar, examples, or clone pins, and review changes to `script/known-failures.txt` before committing.
The script checks out only the `.vb` files of dotnet/samples, dotnet/docs, the Visual Basic compiler and workspace sources of dotnet/roslyn, and selected directories and files of the other repositories it lists into `examples/`; its checkouts are disposable, so keep local work elsewhere.

The tracked `examples/*.vb` files are verbatim MIT-licensed snapshots taken by upstream (see [NOTICE](../NOTICE)) from Microsoft's
[dotnet/samples](https://github.com/dotnet/samples) at commit `3810558800760fc39282cc939bac645735514209`,
[dotnet/docs](https://github.com/dotnet/docs) at commit `7460ede22123a70603267df744ddb66aaca69f5e`, and
[dotnet/roslyn](https://github.com/dotnet/roslyn) at commit `93fbfb031e738adf2cfbdf95a5421e7f865f9efd`.
They are independent of the clone pins in `script/parse-examples`.

| Example                    | Source                                                                                                        | Constructs                                                                                                                                              |
| -------------------------- | ------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `winforms-form.vb`         | dotnet/samples `windowsforms/formatting-utility/vb/Form1.vb`                                                  | `Handles` clauses on event handlers, multi-line `If`, `Try`/`Catch`, string formatting                                                                  |
| `winforms-designer.vb`     | dotnet/samples `windowsforms/formatting-utility/vb/Form1.Designer.vb`                                         | designer-generated code: attributes on their own line, `Partial Class`, `Inherits` on its own line, `WithEvents` fields, `Me.` member assignments       |
| `async-await.vb`           | dotnet/samples `async/async-and-await/vb/ParallelAsyncExample/MainWindow.xaml.vb`                             | `Async`/`Await`, `Task(Of T)`, `Task.WhenAll`, lambdas                                                                                                  |
| `game-of-life.vb`          | dotnet/samples `windowsforms/Conway's-Game-of-Life/VB/Conway's-Game-of-Life/Program/core/Animation.vb`        | a jagged array field (`(99)()`), nested `For` loops, `Do ... Loop`, `Select Case`                                                                       |
| `linq-queries.vb`          | dotnet/docs `samples/snippets/visualbasic/VS_Snippets_VBCSharp/VbLINQWalkthrough/VB/Class1.vb`                | LINQ queries split across lines, `Where`, `Order By`, `Into` with aggregates                                                                            |
| `custom-events.vb`         | dotnet/docs `docs/standard/events/snippets/how-to-handle-multiple-events-using-event-properties/vb/Sensor.vb` | `Custom Event` with `AddHandler`/`RemoveHandler`/`RaiseEvent` accessors, a shared `EventHandlerList`                                                    |
| `operators.vb`             | dotnet/docs `samples/snippets/visualbasic/VS_Snippets_VBCSharp/VbVbalrStatements/VB/class7.vb`                | operator overloading, including a `CType` conversion operator                                                                                           |
| `error-handling.vb`        | dotnet/docs `samples/snippets/visualbasic/VS_Snippets_VBCSharp/VbVbalrErrorHandling/VB/Class1.vb`             | `On Error GoTo`, `Resume Next`, labels, `Err` object use, `Try`/`Catch`, `Exit Sub`                                                                     |
| `xml-literals.vb`          | dotnet/docs `samples/snippets/visualbasic/VS_Snippets_VBCSharp/VbXMLSamples/VB/XMLSamples7.vb`                | XML literals spread over several lines with attributes, the child and attribute axis properties (`.<phone>`, `.@type`), axis properties in a LINQ query |
| `preprocessor-branches.vb` | dotnet/roslyn `src/Compilers/VisualBasic/Portable/Emit/NamespaceSymbolAdapter.vb`                             | `#If DEBUG`/`#Else` branches that each repeat a class's opening lines, and a long `#Else` branch of members                                             |

## Browser and Workers checks

Install Chromium once with `bun playwright install chromium` before running `test/e2e/browser.test.ts`.
Run `test/e2e/workers.test.ts` to exercise both Workers compatibility modes.
