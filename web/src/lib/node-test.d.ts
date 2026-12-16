// Minimal ambient types for Node's built-in test runner, so svelte-check type-checks the
// *.test.ts files without @types/node (no new dependencies). Only what the tests use.

declare module 'node:test' {
  type Body = () => void | Promise<void>;
  export function test(name: string, fn: Body): Promise<void>;
  export function describe(name: string, fn: Body): Promise<void>;
}

declare module 'node:assert/strict' {
  interface StrictAssert {
    equal(actual: unknown, expected: unknown, message?: string): void;
    notEqual(actual: unknown, expected: unknown, message?: string): void;
    deepEqual(actual: unknown, expected: unknown, message?: string): void;
    ok(value: unknown, message?: string): asserts value;
    throws(fn: () => unknown, error?: unknown, message?: string): void;
  }
  const assert: StrictAssert;
  export default assert;
}
