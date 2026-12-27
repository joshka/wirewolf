// Serves site/dist locally, applying the _headers and _redirects that Cloudflare would.
// Usage: node preview.mjs [port]
import { existsSync, readFileSync, statSync } from "node:fs"
import { createServer } from "node:http"
import { extname, join, normalize } from "node:path"

const dist = join(import.meta.dirname, "dist")
const port = Number(process.argv[2] ?? 7466)
const types = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".wasm": "application/wasm", ".woff2": "font/woff2" }
const matches = (pattern, path) => (pattern.endsWith("*") ? path.startsWith(pattern.slice(0, -1)) : path === pattern)

const redirects = readFileSync(join(dist, "_redirects"), "utf8").trim().split("\n").map((l) => l.split(" "))
const headers = []
for (const line of readFileSync(join(dist, "_headers"), "utf8").trimEnd().split("\n")) {
  if (line.startsWith("/")) headers.push([line, []])
  else headers.at(-1)[1].push(line.trim().split(/: (.*)/, 2))
}

createServer((req, res) => {
  const path = decodeURIComponent(new URL(req.url, "http://localhost").pathname)
  let file = redirects.find(([from]) => matches(from, path))?.[1] ?? path
  if (file.endsWith("/")) file += "index.html"
  // As Cloudflare does, a directory without its slash goes to the page with one.
  if (!extname(file) && existsSync(join(dist, normalize(file), "index.html")) && !file.endsWith("/")) return res.writeHead(307, { location: `${path}/` }).end()
  const full = join(dist, normalize(file))
  if (!full.startsWith(dist) || !existsSync(full) || !statSync(full).isFile()) return res.writeHead(404).end("Not found")
  for (const [pattern, list] of headers) if (matches(pattern, path)) for (const [name, value] of list) res.setHeader(name, value)
  res.writeHead(200, { "content-type": types[extname(full)] ?? "application/octet-stream" }).end(readFileSync(full))
}).listen(port, "127.0.0.1", () => console.log(`http://127.0.0.1:${port}`))
