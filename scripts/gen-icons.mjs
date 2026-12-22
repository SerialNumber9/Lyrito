import fs from "node:fs";
import { Resvg } from "@resvg/resvg-js";

const svg = fs.readFileSync(new URL("../web/icon.svg", import.meta.url));
const dir = new URL("../src-tauri/icons/", import.meta.url);
fs.mkdirSync(dir, { recursive: true });

function write(name, data) {
  const file = new URL(name, dir);
  if (!fs.existsSync(file) || !fs.readFileSync(file).equals(data)) {
    fs.writeFileSync(file, data);
  }
}

// Render each Windows DPI variant directly from the same artwork as the header.
const sizes = [16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256];
const directory = Buffer.alloc(6 + sizes.length * 16);
directory.writeUInt16LE(1, 2);
directory.writeUInt16LE(sizes.length, 4);
let offset = directory.length;
const images = sizes.map((size, i) => {
  const png = new Resvg(svg, { fitTo: { mode: "width", value: size } }).render().asPng();
  const entry = directory.subarray(6 + i * 16);
  entry[0] = entry[1] = size === 256 ? 0 : size;
  entry.writeUInt16LE(1, 4);
  entry.writeUInt16LE(32, 6);
  entry.writeUInt32LE(png.length, 8);
  entry.writeUInt32LE(offset, 12);
  offset += png.length;
  if (size === 32 || size === 128) write(size + "x" + size + ".png", png);
  if (size === 256) {
    write("128x128@2x.png", png);
    write("icon.png", png);
  }
  return png;
});
write("icon.ico", Buffer.concat([directory, ...images]));
