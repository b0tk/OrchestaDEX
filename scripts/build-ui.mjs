import { build } from "esbuild";
import fs from "node:fs";
import path from "node:path";

const root = process.cwd();
const distDir = path.join(root, "ui", "dist");
fs.mkdirSync(distDir, { recursive: true });

await build({
  entryPoints: [path.join(root, "ui", "src", "vendor.js")],
  bundle: true,
  minify: true,
  format: "iife",
  outfile: path.join(distDir, "vendor.bundle.js"),
  platform: "browser",
  target: ["safari14", "chrome100"],
});

const xtermCss = path.join(root, "node_modules", "@xterm", "xterm", "css", "xterm.css");
fs.copyFileSync(xtermCss, path.join(distDir, "xterm.css"));
console.log("Built ui/dist/vendor.bundle.js and copied xterm.css");
