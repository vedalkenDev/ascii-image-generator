// Run with node --test scripts/png-zip.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { PngZip } from "../studio/png-zip.js";

test("a standard ZIP reader recovers every image under a unique, portable filename", async () => {
  const names = ["../CON.png", "a.jpg", "a.JPG", "A.PNG", "a\\b/c*.webp", "💡", "光".repeat(300)];
  const zip = new PngZip();
  const bytes = names.map((name, index) => {
    const data = Buffer.from([0, 255, 1, index]);
    zip.add(name, data);
    return data.toString("hex");
  });
  const blob = zip.finish();
  assert.equal(blob.type, "application/zip");
  const files = JSON.parse(execFileSync("python3", ["-c", `
import io, json, sys, zipfile
with zipfile.ZipFile(io.BytesIO(sys.stdin.buffer.read())) as archive:
    print(json.dumps([(name, archive.read(name).hex()) for name in archive.namelist()]))
`], {input:Buffer.from(await blob.arrayBuffer())}));
  assert.deepEqual(files.map(([,data]) => data), bytes);
  assert.equal(new Set(files.map(([name]) => name.toLowerCase())).size, names.length);
  for (const [name] of files) {
    assert.match(name, /^[\p{L}\p{N}_-]+\.png$/u);
    assert(Buffer.byteLength(name) < 256);
  }
});
