import fs from 'node:fs';
import path from 'node:path';

import { Language, Parser } from '@willbooster/web-tree-sitter';
import { expect, test } from 'vitest';

const Root = path.join(import.meta.dirname, '../..');
// The Wasm build is the one the package ships.
const WasmPath = path.join(Root, 'tree-sitter-vbnet.wasm');
await Parser.init();
const parser = new Parser();
parser.setLanguage(await Language.load(WasmPath));

// The tests load the existing Wasm build, so a stale one would hide an edit that makes error recovery slower than linear.
test('uses a Wasm build built from the current parser', () => {
  const grammarModules = fs.readdirSync(path.join(Root, 'grammar')).map((name) => path.join('grammar', name));
  const sources = [
    'grammar.js',
    ...grammarModules,
    'tree-sitter.json',
    'src/parser.c',
    'src/scanner.c',
    'src/tree_sitter/parser.h',
  ].map((name) => fs.statSync(path.join(Root, name)).mtimeMs);
  expect(
    Math.max(...sources) > fs.statSync(WasmPath).mtimeMs,
    'the grammar or src/ changed after the Wasm build was built; run `bun run build/ci`'
  ).toBe(false);
});

test('recovers from an error on each line in linear time', { timeout: 60_000 }, () => {
  expectLinearErrorParse('$ a\n'.repeat(2000), '$ a\n'.repeat(20_000));
});

test(
  'recovers from unterminated strings, XML literals, blocks, and directives in linear time',
  { timeout: 60_000 },
  () => {
    for (const [opener, line] of [
      ['Module M\n  Dim s = "\n', '  Dim x = 1\n'],
      ['Module M\n  Dim s = $"\n', '  Dim x = {1}\n'],
      ['Module M\n  Dim x = <root>\n', '  <child a="1">text</child>\n'],
      ['Module M\n  Dim x = <!-- \n', '  text\n'],
      ['Module M\n  Sub S()\n', '    If x Then\n'],
      ['Module M\n  Sub S()\n', '    x = <![CDATA[\n'],
      ['Module M\n  Sub S()\n', '    x = <?xml version="1.0"?><![CDATA[\n'],
      ['Module M\n', '#If False\n'],
      ['Module M\n#If A\n', '#Else\n'],
      ['Class C\n', '  Property P\n  <A\n'],
    ] as const) {
      expectLinearErrorParse(`${opener}${line.repeat(1000)}`, `${opener}${line.repeat(10_000)}`);
    }
  }
);

function expectLinearErrorParse(small: string, large: string): void {
  parseCpuTime(small);
  parseCpuTime(large);
  const samples = [];
  let passing = 0;
  for (let run = 0; run < 5 && passing < 3; run++) {
    const smallTime = parseCpuTime(small);
    const largeTime = parseCpuTime(large);
    const ratio = largeTime / smallTime;
    samples.push({ smallTime, largeTime, ratio });
    if (ratio < 18) passing++;
  }
  expect(passing, `parse CPU microseconds: ${JSON.stringify(samples)}`).toBe(3);
}

function parseCpuTime(source: string): number {
  const start = process.threadCpuUsage();
  let elapsed = 0;
  let parses = 0;
  // Individual parses can finish within one CPU timer tick on Linux and ARM runners.
  do {
    const tree = parser.parse(source);
    if (!tree) throw new Error('The parser returned no tree');
    const { hasError } = tree.rootNode;
    tree.delete();
    expect(hasError).toBe(true);
    parses++;
    const { system, user } = process.threadCpuUsage(start);
    elapsed = system + user;
  } while (elapsed < 20_000);
  return elapsed / parses;
}
