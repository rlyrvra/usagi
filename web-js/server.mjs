// web-js/server.mjs (v1.0)
// The dev server: serves the project directory at /, the runtime at
// /src + /vendor, the engine's runtime Lua at /runtime-lua, the bundled
// font at /runtime-font, and generates the /__manifest module map.
//
//   node server.mjs <project-dir> [--port 8123]
//
// The manifest: modules (dotted name -> relative path), sprites (named
// images under sprites/), data (files under data/), shaders (.fs under
// shaders/). Modules are every .lua in the project except meta/, debug
// stubs are kept (they are game code), and the tree mirrors the engine's
// Bundle::from_project rules: main.lua plus everything beside it, .zed/
// and hidden dirs excluded.
import http from "node:http";
import fs from "node:fs";
import path from "node:path";

const args = process.argv.slice(2);
let projectDir = null;
let port = 8123;
for (let i = 0; i < args.length; i++) {
  if (args[i] === "--port") port = parseInt(args[++i], 10);
  else projectDir = args[i];
}
if (!projectDir) {
  console.error("usage: node server.mjs <project-dir> [--port 8123]");
  process.exit(1);
}
projectDir = path.resolve(projectDir);
import { fileURLToPath } from "node:url";
const runtimeDir = path.dirname(fileURLToPath(import.meta.url));
const engineDir  = path.resolve(runtimeDir, "..");

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".lua": "text/plain; charset=utf-8",
  ".json": "application/json",
  ".png": "image/png",
  ".wasm": "application/wasm",
  ".wav": "audio/wav",
  ".ogg": "audio/ogg",
  ".fs": "text/plain; charset=utf-8",
  ".md": "text/plain; charset=utf-8",
};

function listFiles(root, dir, out) {
  let entries;
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return out;
  }
  const rel = path.relative(root, dir);
  for (const e of entries) {
    const full = path.join(dir, e.name);
    if (e.isDirectory()) {
      // the engine's Bundle rule: hidden dirs everywhere, and the ROOT-level
      // meta/ stub dir (game meta/ subdirectories are modules, not stubs)
      if (e.name.startsWith(".") || (e.name === "meta" && rel === "")) continue;
      listFiles(root, full, out);
    } else if (e.isFile()) {
      out.push(path.relative(root, full).split(path.sep).join("/"));
    }
  }
  return out;
}

function buildManifest() {
  const files = listFiles(projectDir, projectDir, []);
  const modules = {};
  for (const f of files) {
    if (f.endsWith(".lua")) {
      const name = f.slice(0, -4).split("/").join(".");
      modules[name] = f;
    }
  }
  // the entry module: main.lua at the root wins (Bundle::from_project rule)
  const sprites = [];
  const data = [];
  const shaders = [];
  for (const f of files) {
    if (f.startsWith("sprites/") && f.endsWith(".png")) {
      sprites.push(path.basename(f, ".png"));
    } else if (f.startsWith("data/") && f.endsWith(".json")) {
      data.push(f.slice(5));
    } else if (f.startsWith("shaders/") && f.endsWith(".fs")) {
      shaders.push(path.basename(f, ".fs"));
    }
  }
  sprites.sort();
  data.sort();
  shaders.sort();
  return { modules, sprites, data, shaders, entry: modules.main || "main.lua" };
}

const manifest = buildManifest();
console.log(
  `project: ${projectDir} (${Object.keys(manifest.modules).length} modules, ` +
    `${manifest.sprites.length} sprites, ${manifest.data.length} data, ${manifest.shaders.length} shaders)`,
);

function serveFile(res, filePath) {
  const ext = path.extname(filePath).toLowerCase();
  const type = MIME[ext] || "application/octet-stream";
  try {
    const data = fs.readFileSync(filePath);
    res.writeHead(200, { "Content-Type": type, "Cache-Control": "no-cache" });
    res.end(data);
    return true;
  } catch {
    return false;
  }
}

const server = http.createServer(async (req, res) => {
  const url = new URL(req.url, "http://localhost");
  const p = decodeURIComponent(url.pathname);

  if (p === "/__manifest") {
    res.writeHead(200, { "Content-Type": "application/json", "Cache-Control": "no-cache" });
    res.end(JSON.stringify(manifest));
    return;
  }

  if (p === "/" || p === "/index.html") {
    if (serveFile(res, path.join(projectDir, "index.html"))) return;
    if (serveFile(res, path.join(runtimeDir, "shell.html"))) return;
    res.writeHead(404);
    res.end("no shell");
    return;
  }
  if (p === "/shell.html") {
    if (serveFile(res, path.join(runtimeDir, "shell.html"))) return;
    res.writeHead(404);
    res.end();
    return;
  }
  if (p.startsWith("/src/") || p.startsWith("/vendor/")) {
    if (serveFile(res, path.join(runtimeDir, p.slice(1)))) return;
    res.writeHead(404);
    res.end();
    return;
  }
  if (p.startsWith("/runtime-lua/")) {
    if (serveFile(res, path.join(engineDir, "runtime", p.slice("/runtime-lua/".length)))) return;
    res.writeHead(404);
    res.end();
    return;
  }
  if (p.startsWith("/runtime-font/")) {
    if (serveFile(res, path.join(engineDir, "assets", p.slice("/runtime-font/".length)))) return;
    res.writeHead(404);
    res.end();
    return;
  }
  // project files (game assets, music, sfx, data, shaders, sprites...)
  if (serveFile(res, path.join(projectDir, p))) return;
  res.writeHead(404, { "Content-Type": "text/plain" });
  res.end("404: " + p);
});

server.listen(port, () => {
  console.log(`usagi web-js serving http://localhost:${port}/`);
  console.log(`  runtime: ${runtimeDir}`);
  console.log(`  engine:  ${engineDir}`);
});
