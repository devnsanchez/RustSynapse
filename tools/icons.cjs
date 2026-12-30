// Only needed after editing assets/RustSynapse.svg. Cargo uses the checked-in ICO.
// npm install --prefix target/icon-tools --no-save --no-package-lock --ignore-scripts @resvg/resvg-js@2.6.2
// node tools/icons.cjs
const { readFileSync, writeFileSync } = require('node:fs')
const { join } = require('node:path')
const { Resvg } = require('../target/icon-tools/node_modules/@resvg/resvg-js')

const assets = join(__dirname, '..', 'assets')
const svg = readFileSync(join(assets, 'RustSynapse.svg'), 'utf8')
const sizes = [16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256]

function frame(size) {
  return new Resvg(svg, {
    fitTo: { mode: 'width', value: size },
    font: { loadSystemFonts: false }
  }).render().asPng()
}

function main() {
  const frames = sizes.map(frame)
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

main()
