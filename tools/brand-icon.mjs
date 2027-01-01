// Offline artwork export. The Windows build consumes the checked-in ICO.
import { execFileSync } from "node:child_process";
import { writeFileSync } from "node:fs";

const sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];
const directory = Buffer.alloc(6 + 16 * sizes.length);
directory.writeUInt16LE(1, 2); // ICO
directory.writeUInt16LE(sizes.length, 4);
let offset = directory.length;
const images = sizes.map((size, index) => {
  const suffix = size <= 24 ? `-${size}` : "";
  const png = execFileSync("rsvg-convert", [
    "-w", String(size), `assets/brand/lattide${suffix}.svg`,
  ]);
  const entry = 6 + 16 * index;
  // A zero dimension in an ICO directory entry denotes 256 pixels.
  directory[entry] = directory[entry + 1] = size % 256;
  directory.writeUInt16LE(1, entry + 4);
  directory.writeUInt16LE(32, entry + 6);
  directory.writeUInt32LE(png.length, entry + 8);
  directory.writeUInt32LE(offset, entry + 12);
  offset += png.length;
  return png;
});
writeFileSync("assets/brand/lattide.ico", Buffer.concat([directory, ...images]));
