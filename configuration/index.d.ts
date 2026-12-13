export type ByteRange = { start: number; end: number };

export interface Projection {
  source: string;
  code: string;
  excluded: ByteRange[] | undefined;
  definitions: ByteRange[];
  branches: {
    group: number;
    directive: ByteRange;
    condition: ByteRange | undefined;
    body: ByteRange;
    active: boolean;
  }[];
  testedSymbols: string[];
  externalSymbols: string[];
  lineStarts: number[];
  byteOffsets: Uint32Array;
}

/**
 * Omit definitions to round-trip written source without build metadata.
 * Pass definitions for exact branch ranges. Use [] for a build that defines no constants.
 * Each definition is `NAME` (True) or `NAME=VALUE` as in `vbc -define:`, such as `CONFIG="Debug"` or `LEVEL=2`.
 * Explicit selection throws an Error synchronously for invalid definitions,
 * unmatched groups, invalid active #Const directives or conditions it evaluates or cannot evaluate exactly.
 * It records skipped conditions without evaluating them.
 * Parse code with web-tree-sitter and use byteOffsets[node.startIndex] for UTF-8.
 * All ranges and lineStarts use original UTF-8 bytes. A surrogate pair maps
 * both code units to the start of the corresponding source character.
 */
export function project(source: string, definitions?: string[]): Projection;

type WasmExports = typeof globalThis extends { WebAssembly: { Instance: { prototype: { exports: infer E } } } }
  ? E
  : Record<string, unknown>;
type WasmModule = typeof globalThis extends { WebAssembly: { Module: { prototype: infer M } } } ? M & object : never;
// DOM Module has no members. A plain union would also admit URLs, DataViews and promises of paths.
type Compiled<T> = T extends WasmModule ? (keyof T extends keyof WasmModule ? T : never) : never;
type Binary<T> = ArrayBuffer | Uint8Array | Compiled<NoInfer<T>>;
type Payload<T> = Response | Binary<T>;
type Input<T> = string | Request | URL | Payload<T> | Promise<Payload<T>>;

export function initSync<T>(options: { module: T & Binary<T> }): WasmExports;
/** Await a URL before passing it in. Only responses, bytes and compiled modules may be promised. */
export default function init<T>(options?: { module_or_path: T & Input<Awaited<T>> }): Promise<WasmExports>;
