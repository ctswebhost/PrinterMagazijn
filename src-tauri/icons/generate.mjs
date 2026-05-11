// Generates all the icon sizes Tauri needs from the source PNG.
// Run once: `node generate.mjs` (requires `sharp` + `to-ico` available).

import sharp from 'sharp';
import toIco from 'to-ico';
import { readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const src  = path.resolve(here, '..', '..', 'src', 'assets', 'icon.png');

async function out(size, name) {
  await sharp(src).resize(size, size).png().toFile(path.join(here, name));
  console.log('✓', name);
}

await out(32,  '32x32.png');
await out(128, '128x128.png');
await out(256, '128x128@2x.png');
await out(256, 'icon.png');
await out(32,  'tray.png'); // tray icon usually 32px

const sizes = [16, 24, 32, 48, 64, 128, 256];
const buffers = [];
for (const s of sizes) {
  buffers.push(await sharp(src).resize(s, s).png().toBuffer());
}
const ico = await toIco(buffers);
writeFileSync(path.join(here, 'icon.ico'), ico);
console.log('✓ icon.ico');
