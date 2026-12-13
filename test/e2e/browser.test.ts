import { Language, Parser } from '@willbooster/web-tree-sitter';
import runtimeUrl from '@willbooster/web-tree-sitter/web-tree-sitter.wasm?url';
import { expect, test } from 'vitest';

import init, { project } from '../../configuration/index.js';
import configurationUrl from '../../configuration/index_bg.wasm?url';
import vbnetUrl from '../../tree-sitter-vbnet.wasm?url';
import { Source, Tree } from '../fixtures/parse.js';

test('parses VB.NET in a browser, loading the Wasm files over HTTP', async () => {
  await Parser.init({ locateFile: () => runtimeUrl });
  const parser = new Parser();
  parser.setLanguage(await Language.load(vbnetUrl));
  expect(parser.parse(Source)?.rootNode.toString()).toBe(Tree);
});

test('selects a VB.NET build in a browser and maps nodes to original UTF-8 bytes', async () => {
  await Parser.init({ locateFile: () => runtimeUrl });
  const parser = new Parser();
  parser.setLanguage(await Language.load(vbnetUrl));
  await init({ module_or_path: configurationUrl });
  const comment = "' \uD800 and \uDFFF";
  const source = `#If CONFIG = "Debug" Then\r\n' 💡\r\n#Else\r\nClass Café\r\nEnd Class\r\n#End If\r\n${comment}`;
  const written = project(source);
  expect(written.code).toBe(source);
  expect(written.excluded).toBeUndefined();
  expect(written.branches).toHaveLength(0);
  const build = project(source, ['CONFIG="Release"']);
  expect(build.code.endsWith(comment)).toBe(true);
  expect(build.branches.map((branch) => branch.active)).toEqual([false, true]);
  expect(build.branches[0]?.condition).toEqual({ start: 4, end: 20 });
  expect(build.externalSymbols).toEqual(['CONFIG']);
  const tree = parser.parse(build.code)!;
  try {
    expect(tree.rootNode.hasError).toBe(false);
    const name = tree.rootNode.descendantsOfType('class_block')[0]!.childForFieldName('name')!;
    const bytes = new TextEncoder().encode(source);
    const span = bytes.subarray(build.byteOffsets[name.startIndex], build.byteOffsets[name.endIndex]);
    expect(new TextDecoder().decode(span)).toBe('Café');
    expect(build.lineStarts[name.startPosition.row]).toBe(build.branches[1]?.body.start);
  } finally {
    tree.delete();
    parser.delete();
  }
});
