// wbfy:start oxlint-base
import type { OxlintConfig } from 'oxlint';

import oxlintBaseConfig from '@willbooster/oxlint-config';

const oxlintResolvedConfig: OxlintConfig = structuredClone(oxlintBaseConfig);
oxlintResolvedConfig.options = { ...oxlintResolvedConfig.options, typeAware: true, typeCheck: true };
// wbfy:end oxlint-base

// Keep generated bindings and the grammar's upstream conventions for easier comparison.
oxlintResolvedConfig.ignorePatterns = [
  ...(oxlintResolvedConfig.ignorePatterns ?? []),
  'bindings/**',
  'grammar.js',
  'grammar/**',
];

// wbfy:start oxlint-export
export default oxlintResolvedConfig;
// wbfy:end oxlint-export
