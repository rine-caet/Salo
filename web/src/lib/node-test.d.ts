// Minimal ambient types for Node's built-in test runner, so svelte-check type-checks the
// *.test.ts files without @types/node (no new dependencies). Covers the common runner and
// assert API so parallel plans don't each have to extend it.

declare module 'node:test' {
  type Body = () => void | Promise<void>;
  interface TestFn {
    (name: string, fn: Body): Promise<void>;
    skip(name: string, fn?: Body): Promise<void>;
    only(name: string, fn: Body): Promise<void>;
    todo(name: string, fn?: Body): Promise<void>;
  }
  export const test: TestFn;
  export const it: TestFn;
  export function describe(name: string, fn: Body): Promise<void>;
  export function before(fn: Body): void;
  export function after(fn: Body): void;
  export function beforeEach(fn: Body): void;
  export function afterEach(fn: Body): void;
}

declare module 'node:assert/strict' {
  interface StrictAssert {
    (value: unknown, message?: string): asserts value;
    equal(actual: unknown, expected: unknown, message?: string): void;
    notEqual(actual: unknown, expected: unknown, message?: string): void;
    strictEqual(actual: unknown, expected: unknown, message?: string): void;
    notStrictEqual(actual: unknown, expected: unknown, message?: string): void;
    deepEqual(actual: unknown, expected: unknown, message?: string): void;
    notDeepEqual(actual: unknown, expected: unknown, message?: string): void;
    deepStrictEqual(actual: unknown, expected: unknown, message?: string): void;
    ok(value: unknown, message?: string): asserts value;
    throws(fn: () => unknown, error?: unknown, message?: string): void;
    doesNotThrow(fn: () => unknown, message?: string): void;
    rejects(fn: Promise<unknown> | (() => Promise<unknown>), error?: unknown, message?: string): Promise<void>;
    doesNotReject(fn: Promise<unknown> | (() => Promise<unknown>), message?: string): Promise<void>;
    match(value: string, regexp: RegExp, message?: string): void;
    doesNotMatch(value: string, regexp: RegExp, message?: string): void;
    fail(message?: string): never;
  }
  const assert: StrictAssert;
  export default assert;
}
