// A file contains exactly the link fragment, including its version.
export const limit = 4096;
const prefix = "#ascii-look=1:";

export function isLookHash(hash) {
  return /^#ascii-look(?:=|$)/.test(hash);
}

export function fragment(recipe) {
  const value = prefix + encodeURIComponent(recipe);
  if (value.length > limit) throw Error("Look too large");
  return value;
}

export function readLook(value, canonical) {
  if (value.length > limit || !value.startsWith(prefix)) throw Error("Unsupported look");
  const recipe = canonical(decodeURIComponent(value.slice(prefix.length)));
  if (fragment(recipe) !== value) throw Error("Invalid look");
  return recipe;
}

export function readLink(value, canonical) {
  if (value.length > limit * 2) throw Error("Link too long");
  const url = new URL(value);
  if (!/^https?:$/.test(url.protocol) || url.search || url.username || url.password) throw Error("Invalid link");
  return readLook(url.hash, canonical);
}
