// Display-name validation (docs/netplay-protocol.md): lone surrogates are refused, as the engine's own server does.

import { describe, expect, it } from "vitest";
import { nameOk } from "../src/protocol";

describe("nameOk", () => {
  it("rejects a lone high surrogate", () => {
    expect(nameOk("\ud800")).toBe(false);
    expect(nameOk("ab\ud83d")).toBe(false);
  });

  it("rejects a lone low surrogate", () => {
    expect(nameOk("\udc00")).toBe(false);
    expect(nameOk("\udc00x")).toBe(false);
  });

  it("accepts a valid surrogate pair and plain names", () => {
    expect(nameOk("😀")).toBe(true);
    expect(nameOk("Ada")).toBe(true);
  });
});
