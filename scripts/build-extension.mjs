#!/usr/bin/env node
// Builds the "Send to ASCII" extension for Chromium and Firefox from
// extension/src, and packs reproducible ZIPs into downloads/ for the site.
//
//   node scripts/build-extension.mjs            unpacked builds + downloads/
//   node scripts/build-extension.mjs --test --generator http://localhost:8123/ \
//        --grant http://127.0.0.1:8124/* --out /some/dir
//                                               a test build, no ZIPs
//
// The ZIPs carry fixed timestamps and sorted entries, so the same source
// always gives the same bytes and the same SHA-256.

import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { crc32, deflateRawSync } from "node:zlib";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const SRC = join(ROOT, "extension", "src");
const VERSION = "1.0.2";
const PRODUCTION = "https://vedalkendev.github.io/ascii-image-generator/";
const GECKO_ID = "send-to-ascii@vedalkendev.github.io";

const args = process.argv.slice(2);
const flag = (name) => args.includes(name);
const value = (name) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
};
const many = (name) => args.flatMap((a, i) => (a === name ? [args[i + 1]] : []));

const test = flag("--test");
const generator = value("--generator") ?? PRODUCTION;
const out = value("--out") ?? join(ROOT, "extension", "build");
const grants = many("--grant");
if (!/^https?:\/\/[^/]+\/(.*\/)?$/.test(generator)) throw new Error(`--generator must end in "/": ${generator}`);

function manifest(browser) {
  const base = {
    manifest_version: 3,
    name: "Send to ASCII",
    short_name: "Send to ASCII",
    version: VERSION,
    description: "Send an image from any page to the Cosmic Archive ASCII generator.",
    homepage_url: PRODUCTION,
    icons: { 16: "icons/16.png", 32: "icons/32.png", 48: "icons/48.png", 128: "icons/128.png" },
    action: {
      default_title: "Send to ASCII",
      default_popup: "popup.html",
      default_icon: { 16: "icons/16.png", 32: "icons/32.png" },
    },
    // activeTab: the page the person acted on, only for that action.
    // storage: the latest transfer's status, kept for the session only.
    permissions: ["activeTab", "contextMenus", "scripting", "storage"],
    // The generator first: the popup reads it from here.
    host_permissions: [generator + "*", ...grants],
    // Asked for one host at a time, only when a site refuses to share an image.
    optional_host_permissions: ["https://*/*", "http://*/*"],
    content_scripts: [{ matches: [generator + "*"], js: ["bridge.js"], run_at: "document_idle" }],
    commands: {
      "start-pick": {
        suggested_key: { default: "Alt+Shift+A" },
        description: "Pick an image on this page to send to ASCII",
      },
    },
  };
  if (browser === "chromium") {
    return { ...base, minimum_chrome_version: "121", background: { service_worker: "background.js" } };
  }
  return {
    ...base,
    background: { scripts: ["background.js"] },
    browser_specific_settings: {
      gecko: {
        id: GECKO_ID,
        strict_min_version: "140.0",
        data_collection_permissions: { required: ["none"] },
      },
    },
  };
}

function sourceFiles() {
  const walk = (dir) =>
    readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
      e.name.startsWith(".") ? [] : e.isDirectory() ? walk(join(dir, e.name)) : [join(dir, e.name)],
    );
  return walk(SRC)
    .map((p) => relative(SRC, p).split("\\").join("/"))
    .sort();
}

function files(browser) {
  const config = `const CONFIG = ${JSON.stringify({ generator, test })};\n`;
  const entries = new Map();
  for (const name of sourceFiles()) {
    let bytes = readFileSync(join(SRC, name));
    if (name === "background.js") bytes = Buffer.concat([Buffer.from(config), bytes]);
    entries.set(name, bytes);
  }
  entries.set("manifest.json", Buffer.from(JSON.stringify(manifest(browser), null, 2) + "\n"));
  return new Map([...entries].sort(([a], [b]) => (a < b ? -1 : 1)));
}

// A plain ZIP: deflate, no extra fields, every entry dated 1980-01-01.
function zip(entries) {
  const locals = [];
  const centrals = [];
  let offset = 0;
  const DOS_TIME = 0;
  const DOS_DATE = (0 << 9) | (1 << 5) | 1;
  for (const [name, data] of entries) {
    const nameBytes = Buffer.from(name, "utf8");
    const packed = deflateRawSync(data, { level: 9 });
    const crc = crc32(data);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0x0800, 6);
    local.writeUInt16LE(8, 8);
    local.writeUInt16LE(DOS_TIME, 10);
    local.writeUInt16LE(DOS_DATE, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(packed.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(nameBytes.length, 26);
    local.writeUInt16LE(0, 28);
    locals.push(local, nameBytes, packed);

    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(0x0800, 8);
    central.writeUInt16LE(8, 10);
    central.writeUInt16LE(DOS_TIME, 12);
    central.writeUInt16LE(DOS_DATE, 14);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(packed.length, 20);
    central.writeUInt32LE(data.length, 24);
    central.writeUInt16LE(nameBytes.length, 28);
    central.writeUInt32LE(offset, 42);
    centrals.push(central, nameBytes);
    offset += local.length + nameBytes.length + packed.length;
  }
  const directory = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(entries.size, 8);
  end.writeUInt16LE(entries.size, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, directory, end]);
}

const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

const summary = [];
for (const browser of ["chromium", "firefox"]) {
  const entries = files(browser);
  const dir = join(out, browser);
  rmSync(dir, { recursive: true, force: true });
  for (const [name, data] of entries) {
    mkdirSync(dirname(join(dir, name)), { recursive: true });
    writeFileSync(join(dir, name), data);
  }
  summary.push({ browser, entries, dir });
}

if (!test) {
  const downloads = join(ROOT, "downloads");
  mkdirSync(downloads, { recursive: true });
  const listing = { name: "Send to ASCII", version: VERSION, files: [] };
  const sums = [];
  for (const { browser, entries } of summary) {
    const file = `send-to-ascii-${browser}.zip`;
    const bytes = zip(entries);
    writeFileSync(join(downloads, file), bytes);
    const hash = sha256(bytes);
    sums.push(`${hash}  ${file}`);
    listing.files.push({ browser, file, bytes: bytes.length, sha256: hash });
  }
  writeFileSync(join(downloads, "SHA256SUMS"), sums.join("\n") + "\n");
  writeFileSync(join(downloads, "send-to-ascii.json"), JSON.stringify(listing, null, 2) + "\n");
  for (const f of listing.files) console.log(`${f.sha256}  ${f.file}  ${f.bytes} bytes`);
} else {
  for (const { browser, dir } of summary) console.log(`${browser}: ${dir}`);
}
