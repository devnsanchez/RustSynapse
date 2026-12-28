// Only needed after editing assets/RustSynapse.svg. Cargo uses the checked-in ICO.
// npm install --prefix target/icon-tools --no-save sharp@0.34.5
// node tools/icons.cjs
const { readFileSync, writeFileSync } = require('node:fs')
const { join } = require('node:path')
const sharp = require('../target/icon-tools/node_modules/sharp')

const assets = join(__dirname, '..', 'assets')
const svg = readFileSync(join(assets, 'RustSynapse.svg'), 'utf8')
const sizes = [16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256]

async function frame(size) {
  // Enlarge the entire symbol inside the green disc at small sizes.
  const scale = size <= 24 ? 1.3 : size <= 48 ? 1.18 : size === 64 ? 1.1 : 1
  let source = svg.replace('translate(128 128)', `translate(128 128) scale(${scale})`)
  // Keep the stem and the counter distinct on the two smallest grids.
  if (size <= 20) source = source.replace('scale(.8)', size === 16 ? 'scale(.93)' : 'scale(.97)')
  return sharp(Buffer.from(source)).resize(size, size).png().toBuffer()
}

async function main() {
  const frames = await Promise.all(sizes.map(frame))
  const header = Buffer.alloc(6 + 16 * sizes.length)
  header.writeUInt16LE(1, 2)
  header.writeUInt16LE(sizes.length, 4)
  let offset = header.length
  for (const [i, png] of frames.entries()) {
    const entry = 6 + 16 * i
    header[entry] = header[entry + 1] = sizes[i] % 256 // ICO uses zero for 256.
    header.writeUInt16LE(1, entry + 4)
    header.writeUInt16LE(32, entry + 6)
    header.writeUInt32LE(png.length, entry + 8)
    header.writeUInt32LE(offset, entry + 12)
    offset += png.length
  }
  writeFileSync(join(assets, 'RustSynapse.ico'), Buffer.concat([header, ...frames]))
}

main().catch(error => { console.error(error); process.exitCode = 1 })
