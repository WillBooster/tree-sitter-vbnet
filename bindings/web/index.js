import init, { initSync as initialize } from './bindings.js';

export { projectVbnet as project } from './bindings.js';

// wasm-bindgen reads options only on a cache miss and checks constructors in its own realm.
export function initSync(options) {
  return initialize({
    get module() {
      const { module } = options;
      if (module instanceof WebAssembly.Module || module instanceof ArrayBuffer || ArrayBuffer.isView(module)) return module;
      return structuredClone(module);
    },
  });
}

export default async function initializeAsync(options) {
  let consumed = false;
  const result = init({
    get module_or_path() {
      consumed = true;
      return normalize(options?.module_or_path);
    },
  });
  // A cache hit can leave an existing fetch unobserved. Reading an accessor could start a new one.
  for (let owner = options; !consumed && owner; owner = Object.getPrototypeOf(owner)) {
    const field = Object.getOwnPropertyDescriptor(owner, 'module_or_path');
    if (!field) continue;
    void Promise.resolve(field.value).catch(() => {});
    break;
  }
  return result;
}

function normalize(input) {
  if (typeof input?.then === 'function') return Promise.resolve(input).then(normalize);
  if (isForeign(input, globalThis.URL, 'href')) return input.href;
  if (isForeign(input, globalThis.Request, 'method')) return new Request(input);
  if (isForeign(input, globalThis.Response, 'status')) {
    if (!input.ok) throw new Error(`failed to fetch Wasm: ${input.status} ${input.statusText} fetching '${input.url}'`);
    return new Response(input.body, input);
  }
  return input;
}

function isForeign(input, type, property) {
  if (!type || input instanceof type) return false;
  try {
    // Web IDL getters check the receiver across realms even with a custom Symbol.toStringTag.
    Reflect.get(type.prototype, property, input);
    return true;
  } catch {
    return false;
  }
}
