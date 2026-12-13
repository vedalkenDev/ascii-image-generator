// PNGs are already compressed. Store each one in a Blob as it arrives, so
// only the current render and the small ZIP directory need typed arrays.
const MAX_BYTES = 256 * 1024 * 1024;
const crcTable = Uint32Array.from({length:256}, (_, value) => {
  for (let i = 0; i < 8; i++) value = (value >>> 1) ^ (value & 1 ? 0xedb88320 : 0);
  return value;
});

function crc32(bytes) {
  let crc = -1;
  for (const byte of bytes) crc = (crc >>> 8) ^ crcTable[(crc ^ byte) & 255];
  return ~crc;
}

function filename(name, index) {
  const stem = name.replace(/\.[^.]+$/, "").normalize("NFC").replace(/[^\p{L}\p{N}_-]+/gu, "-").replace(/^-+|-+$/g, "");
  // A numeric prefix also disambiguates duplicate names on case-insensitive disks.
  return new TextEncoder().encode(`${String(index).padStart(3, "0")}-${[...stem].slice(0, 56).join("") || "picture"}.png`);
}

export class PngZip {
  #files = [];
  #directory = [];
  #offset = 0;
  #directorySize = 0;

  add(name, png) {
    const path = filename(name, this.#files.length + 1);
    const local = new DataView(new ArrayBuffer(30 + path.length));
    const entry = new DataView(new ArrayBuffer(46 + path.length));
    if (this.#offset + local.byteLength + png.length + this.#directorySize + entry.byteLength + 22 > MAX_BYTES) {
      throw Error("ZIP exceeds 256 MiB. Select fewer pictures and try again.");
    }
    local.setUint32(0, 0x04034b50, true);
    local.setUint16(4, 20, true);
    local.setUint16(6, 0x0800, true); // UTF-8
    local.setUint16(12, 33, true); // 1980-01-01
    local.setUint32(14, crc32(png), true);
    local.setUint32(18, png.length, true);
    local.setUint32(22, png.length, true);
    local.setUint16(26, path.length, true);
    new Uint8Array(local.buffer, 30).set(path);

    entry.setUint32(0, 0x02014b50, true);
    entry.setUint16(4, 20, true);
    new Uint8Array(entry.buffer, 6).set(new Uint8Array(local.buffer, 4, 26));
    entry.setUint32(42, this.#offset, true);
    new Uint8Array(entry.buffer, 46).set(path);
    const file = new Blob([local, png]);
    this.#files.push(file);
    this.#offset += file.size;
    this.#directory.push(entry);
    this.#directorySize += entry.byteLength;
  }

  finish() {
    const end = new DataView(new ArrayBuffer(22));
    end.setUint32(0, 0x06054b50, true);
    end.setUint16(8, this.#files.length, true);
    end.setUint16(10, this.#files.length, true);
    end.setUint32(12, this.#directorySize, true);
    end.setUint32(16, this.#offset, true);
    return new Blob([...this.#files, ...this.#directory, end], {type:"application/zip"});
  }
}
