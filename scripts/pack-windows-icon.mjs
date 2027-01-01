// Repackage the PNGs produced by scripts/Icon.swift without re-encoding them.
// Run after building the Mac iconset when the shared artwork changes.
import {readFileSync, writeFileSync} from "node:fs";
import {resolve} from "node:path";
import {strict as assert} from "node:assert";

const directory = process.argv[2] ?? "target/Hub.iconset";
const destination = process.argv[3] ?? "apps/manager/icons/hub.ico";
const entries = [[16,1], [32,1], [32,2], [128,1], [256,1]];
const header = Buffer.alloc(6 + 16 * entries.length);
header.writeUInt16LE(1,2);
header.writeUInt16LE(entries.length,4);
let offset = header.length;
const images = entries.map(([size,scale], i) => {
  const name = "icon_" + size + "x" + size + (scale === 2 ? "@2x" : "") + ".png";
  const png = readFileSync(resolve(directory,name));
  assert.equal(png.subarray(0,8).toString("hex"),"89504e470d0a1a0a");
  const width = size * scale;
  assert.equal(png.readUInt32BE(16),width);
  assert.equal(png.readUInt32BE(20),width);
  assert.equal(png.readUInt16BE(24),0x0806, "Expected 8-bit RGBA");
  const base = 6 + 16 * i;
  header[base] = header[base+1] = width % 256;
  header.writeUInt16LE(1,base+4);
  header.writeUInt16LE(32,base+6);
  header.writeUInt32LE(png.length,base+8);
  header.writeUInt32LE(offset,base+12);
  offset += png.length;
  return png;
});
writeFileSync(destination, Buffer.concat([header,...images]));
