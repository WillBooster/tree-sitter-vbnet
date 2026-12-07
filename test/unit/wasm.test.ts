import { fileURLToPath } from 'node:url';

import { Language, Parser } from '@willbooster/web-tree-sitter';
import { expect, test } from 'vitest';

import { testCommand } from './run.js';

// The package ships a Wasm build, which another compiler builds than the native one. The first run downloads the WASI
// SDK.
testCommand(
  'parses the corpus in test/corpus as expected with the Wasm build',
  ['script/tree-sitter', 'test', '--wasm'],
  900_000
);

test('preserves the complete XML declaration and document source ranges', async () => {
  const declaration = `<?xml
    version = "1.0" encoding = 'UTF-8' standalone = "yes" ?>`;
  const document = `${declaration}<root/>`;

  await Parser.init();
  const parser = new Parser();
  parser.setLanguage(await Language.load(fileURLToPath(new URL('../../tree-sitter-vbnet.wasm', import.meta.url))));
  const tree = parser.parse(`Module M
Dim value = $"｛${document}｝"
End Module
`);
  try {
    expect(tree?.rootNode.hasError).toBe(false);
    expect(tree?.rootNode.descendantsOfType('xml_declaration')[0]?.text).toBe(declaration);
    expect(tree?.rootNode.descendantsOfType('xml_document')[0]?.text).toBe(document);
  } finally {
    tree?.delete();
    parser.delete();
  }
});
