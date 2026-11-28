// Builds the .ico files from the SVG sources in assets/logo.
//
//   softbezel.svg          -> softbezel.ico          (exe, installer, tray: active)
//   softbezel-disabled.svg -> softbezel-disabled.ico (tray: inactive)
//
// Needs Node.js and @resvg/resvg-js, installed outside the repository:
//   npm install --prefix <dir> @resvg/resvg-js
//   $env:NODE_PATH = "<dir>\node_modules"; node tools\make-icons.cjs
//
// Each size is rendered from the SVG and stored as PNG in the .ico (supported
// since Windows Vista, by rc.exe, windres and Inno Setup).

const fs = require("fs");
const path = require("path");
const { Resvg } = require("@resvg/resvg-js");

// 16/20/24/32/40/48: small icon at 100-250 % scale; 64/256: Explorer views.
const SIZES = [16, 20, 24, 32, 40, 48, 64, 256];
const LOGO = path.join(__dirname, "..", "assets", "logo");

function render(svg, size) {
  return new Resvg(svg, { fitTo: { mode: "width", value: size } }).render().asPng();
}

// ICO file: ICONDIR header, one ICONDIRENTRY per image, then the images.
function ico(images) {
  const header = Buffer.alloc(6 + 16 * images.length);
  header.writeUInt16LE(0, 0); // reserved
  header.writeUInt16LE(1, 2); // type: icon
  header.writeUInt16LE(images.length, 4);
  let offset = header.length;
  images.forEach(({ size, png }, i) => {
    const e = 6 + 16 * i;
    header.writeUInt8(size >= 256 ? 0 : size, e); // width (0 = 256)
    header.writeUInt8(size >= 256 ? 0 : size, e + 1); // height
    header.writeUInt8(0, e + 2); // palette colors
    header.writeUInt8(0, e + 3); // reserved
    header.writeUInt16LE(1, e + 4); // color planes
    header.writeUInt16LE(32, e + 6); // bits per pixel
    header.writeUInt32LE(png.length, e + 8);
    header.writeUInt32LE(offset, e + 12);
    offset += png.length;
  });
  return Buffer.concat([header, ...images.map((im) => im.png)]);
}

for (const name of ["softbezel", "softbezel-disabled"]) {
  const svg = fs.readFileSync(path.join(LOGO, `${name}.svg`));
  const out = path.join(LOGO, `${name}.ico`);
  fs.writeFileSync(out, ico(SIZES.map((size) => ({ size, png: render(svg, size) }))));
  console.log(`${path.relative(process.cwd(), out)}: ${SIZES.join(", ")} px`);
}
