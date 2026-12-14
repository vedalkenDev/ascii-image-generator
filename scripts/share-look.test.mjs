import { test } from "node:test";
import assert from "node:assert/strict";
import { fragment, isLookHash, readLink, readLook } from "../studio/look-format.js";

const recipe = "v3|colour|170|custom #abc|ramp=2040";
const canonical = value => {
  if (value.trim() !== recipe) throw Error("Invalid recipe");
  return recipe;
};

test("look files and links carry the same recipe and preserve delimiters", () => {
  const value = fragment(recipe);
  assert.equal(value, "#ascii-look=1:v3%7Ccolour%7C170%7Ccustom%20%23abc%7Cramp%3D2040");
  assert.equal(readLook(value, canonical), recipe);
  assert.equal(readLink("https://example.org/tools/ascii/" + value, canonical), recipe);
  assert.equal(isLookHash(value), true);
  assert.equal(isLookHash("#ascii-pick=pair:token"), false);
});

test("reject malformed, noncanonical, foreign and oversized payloads", () => {
  for (const value of ["#ascii-look=2:unknown", "#ascii-look=1:%ff", fragment("unknown"),
    fragment(recipe + " "), fragment(recipe) + "&caption=private", "#ascii-pick=1:picture"]) {
    assert.throws(() => readLook(value, canonical));
  }
  assert.throws(() => readLook("#ascii-look=1:" + "a".repeat(4096), assert.fail), /Unsupported look/);
  for (const base of ["javascript:alert(1)", "https://example.org/?private", "https://user@example.org/"]) {
    assert.throws(() => readLink(base + fragment(recipe), canonical));
  }
});
