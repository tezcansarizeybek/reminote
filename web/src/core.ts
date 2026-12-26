// The shared Rust calculations (rust/core), compiled to core.wasm by `npm run core`.
// Loaded once at startup, so callers stay synchronous.

type Core = {
  memory: WebAssembly.Memory;
  reserve(length: number): number;
  calculate(): number;
  result(): number;
  budget_level(spent: number, limit: number): number;
};
let core: Core | null = null;

/** Tests pass the bytes; the app fetches the file next to its scripts. */
export async function loadCore(bytes?: BufferSource) {
  if (core) return;
  if (!bytes) {
    const res = await fetch(new URL('./core.wasm', import.meta.url));
    if (!res.ok) throw new Error(`core.wasm: ${res.status}`);
    // Not instantiateStreaming: the app shells do not all send the wasm content type.
    bytes = await res.arrayBuffer();
  }
  core = (await WebAssembly.instantiate(bytes)).instance.exports as Core;
}

function loaded(): Core {
  if (!core) throw new Error('core.wasm is not loaded');
  return core;
}

export function calculate<T>(op: 'suggestions' | 'streaks' | 'advance', input: unknown): T {
  const wasm = loaded();
  const bytes = new TextEncoder().encode(JSON.stringify([op, input]));
  // Growing the memory replaces its buffer, so take a new view after every call.
  const at = wasm.reserve(bytes.length);
  new Uint8Array(wasm.memory.buffer, at, bytes.length).set(bytes);
  const length = wasm.calculate();
  if (!length) throw new Error(`core.wasm refused ${op}`);
  return JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, wasm.result(), length))) as T;
}

/** 0 fine, 1 close to the limit, 2 over it. */
export const budgetRank = (spent: number, limit: number) => loaded().budget_level(spent, limit);
