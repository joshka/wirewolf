// Builds the website into site/dist: the home page, and the dashboard under /demo/ with the
// scripted demo compiled to WebAssembly in place of a server. See docs/website.md.
//
// Needs Rust with the wasm32-unknown-unknown target, Node, and pnpm. Uses wasm-opt if installed.
import { execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { gzipSync } from "node:zlib"
import { PAGES } from "../crates/wirewolf-web/ui-shadcn/docs/pages.ts"
import { incidents, path, verdict } from "./src/render.js"

const ORIGIN = "https://wirewolf.joshka.net"
const REPO = "https://github.com/joshka/wirewolf"

const site = import.meta.dirname
const root = join(site, "..")
const ui = join(root, "crates/wirewolf-web/ui-shadcn")
const target = process.env.CARGO_TARGET_DIR ?? join(root, "target")
const dist = join(site, "dist")
const wasmDir = join(dist, "demo/wasm")
const run = (cmd, args, cwd = root) => execFileSync(cmd, args, { cwd, stdio: "inherit" })
const output = (cmd, args) => execFileSync(cmd, args, { cwd: root, encoding: "utf8" }).trim()

rmSync(dist, { recursive: true, force: true })

// The dashboard, exactly as the server embeds it but served from /demo/.
if (!existsSync(join(ui, "node_modules"))) run("pnpm", ["install", "--frozen-lockfile"], ui)
// Not imported at the top: it needs a package that the line above installs.
const { renderDocs } = await import("../crates/wirewolf-web/ui-shadcn/docs/render.ts")
run("pnpm", ["exec", "vite", "build", "--base", "/demo/", "--outDir", join(dist, "demo"), "--logLevel", "warn"], ui)

// The demo server, as WebAssembly.
run("cargo", ["build", "--locked", "-p", "wirewolf-demo", "--profile", "wasm", "--target", "wasm32-unknown-unknown"])
run(wasmBindgen(), ["--target", "web", "--no-typescript", "--out-dir", wasmDir, join(target, "wasm32-unknown-unknown/wasm/wirewolf_demo.wasm")])
const wasm = join(wasmDir, "wirewolf_demo_bg.wasm")
try {
  run("wasm-opt", ["-Oz", "--strip-debug", wasm, "-o", wasm])
} catch (e) {
  if (e.code !== "ENOENT") throw e
  console.warn("wasm-opt isn't installed, so the demo is larger than it could be (brew install binaryen)")
}
for (const f of ["api.js", "boot.js"]) cpSync(join(site, "demo", f), join(dist, "demo", f))

// boot.js has to run before the dashboard asks for anything.
const demoIndex = join(dist, "demo/index.html")
const dashboard = replaceOnce(
  replaceOnce(readFileSync(demoIndex, "utf8"), '<script type="module"', '<script type="module" src="/demo/boot.js"></script>\n    <script type="module"'),
  "<title>wirewolf</title>",
  '<title>wirewolf demo</title>\n    <meta name="description" content="The wirewolf dashboard on scripted data, running in your browser." />',
)
writeFileSync(demoIndex, dashboard)

// The home page, filled in from the same demo.
const { default: init, DemoServer } = await import(join(wasmDir, "wirewolf_demo.js"))
await init({ module_or_path: readFileSync(wasm) })
const { scenes, data } = readDemo()
const page = {
  origin: ORIGIN,
  repo: REPO,
  faults: Object.entries(FAULTS())
    .map(([id, name], i) => `<button type="button" value="${id}" aria-pressed="${i === 0}">${name}</button>`)
    .join(""),
  path: path(scenes.wifi_loss),
  verdict: verdict(scenes.wifi_loss),
  incidents: incidents(data.incidents),
  // "<" can't end the script element early when it's escaped.
  data: JSON.stringify(data).replaceAll("<", "\\u003c"),
}
const template = readFileSync(join(site, "src/index.html"), "utf8")
writeFileSync(join(dist, "index.html"), template.replace(/\{\{(\w+)\}\}/g, (_, key) => page[key] ?? fail(`no value for {{${key}}}`)))
for (const f of ["style.css", "main.js", "render.js"]) cpSync(join(site, "src", f), join(dist, f))
cpSync(join(site, "public"), dist, { recursive: true })
cpSync(join(ui, "public/favicon.svg"), join(dist, "favicon.svg"))
const fonts = join(ui, "node_modules/@fontsource-variable")
cpSync(join(fonts, "geist/files/geist-latin-wght-normal.woff2"), join(dist, "geist.woff2"))
cpSync(join(fonts, "geist-mono/files/geist-mono-latin-wght-normal.woff2"), join(dist, "geist-mono.woff2"))

buildDocs()

writeFileSync(join(dist, "_headers"), headers())
writeFileSync(join(dist, "_redirects"), redirects())
console.log(`Built site/dist. The demo is ${Math.round(gzipSync(readFileSync(wasm)).length / 1024)} KB gzipped.`)

/** The same documentation the dashboard has, as plain pages that need no script. */
function buildDocs() {
  const template = readFileSync(join(site, "src/docs.html"), "utf8")
  const attribute = (s) => s.replaceAll("&", "&amp;").replaceAll('"', "&quot;").replaceAll("<", "&lt;")
  const address = (slug) => (slug ? `/docs/${slug}/` : "/docs/")
  const version = output("cargo", ["pkgid", "--locked", "-p", "wirewolf"]).split(/[@#]/).pop()
  const docs = renderDocs(address)
  for (const doc of docs) {
    const values = {
      origin: ORIGIN,
      repo: REPO,
      version,
      url: ORIGIN + address(doc.slug),
      title: attribute(doc.title),
      description: attribute(doc.description),
      source: `${REPO}/blob/main/docs/${PAGES.find((p) => p.slug === doc.slug).file}`,
      html: doc.html,
    }
    mkdirSync(join(dist, "docs", doc.slug), { recursive: true })
    writeFileSync(join(dist, "docs", doc.slug, "index.html"), template.replace(/\{\{(\w+)\}\}/g, (_, key) => values[key] ?? fail(`no value for {{${key}}}`)))
  }
  writeFileSync(join(dist, "docs.css"), readFileSync(join(site, "src/docs.css"), "utf8") + readFileSync(join(ui, "docs/docs.css"), "utf8"))
  const urls = ["/", ...docs.map((d) => address(d.slug))].map((u) => `  <url><loc>${ORIGIN}${u}</loc></url>`)
  writeFileSync(join(dist, "sitemap.xml"), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.join("\n")}\n</urlset>\n`)
  writeFileSync(join(dist, "robots.txt"), `User-agent: *\nAllow: /\n\nSitemap: ${ORIGIN}/sitemap.xml\n`)
}

function FAULTS() {
  return {
    wifi_loss: "Local packet loss",
    isp_outage: "ISP outage",
    dns_down: "DNS down",
    captive_portal: "Captive portal",
    healthy: "Healthy",
  }
}

/** Each fault's verdict, and the demo's day of history in five-minute averages. */
function readDemo() {
  const demo = new DemoServer("healthy")
  const history = JSON.parse(demo.history())
  const past = JSON.parse(demo.incidents()).filter((i) => i.id.startsWith("inc-past-")).reverse()
  const start = Date.parse(history[0].at)
  const minute = (t) => Math.round((Date.parse(t) - start) / 60_000)
  const series = {}
  for (const hop of ["gateway", "isp", "internet", "dns", "web"]) {
    const bins = Array.from({ length: 288 }, () => [])
    for (const s of history) if (s.hop === hop && s.rtt_ms != null) bins[Math.floor(minute(s.at) / 5)]?.push(s.rtt_ms)
    series[hop] = bins.map((b) => (b.length ? +(b.reduce((a, c) => a + c) / b.length).toFixed(1) : null))
  }
  const scenes = {}
  for (const id of Object.keys(FAULTS())) {
    if (!demo.set_scenario(id)) fail(`the demo has no ${id} scenario`)
    const { verdict: v, hops } = JSON.parse(demo.now())
    scenes[id] = {
      severity: v.severity,
      headline: v.headline,
      bottom_line: v.bottom_line,
      fix_hint: v.fix_hint,
      blame: v.blame,
      hops: hops.map(({ id, label, status, summary }) => ({ id, label, status, summary })),
    }
  }
  const day = past.map((i) => ({ id: i.id, minute: minute(i.started), minutes: minute(i.ended) - minute(i.started), severity: i.severity, blame: i.blame, pattern: i.pattern }))
  return { scenes, data: { scenes, incidents: day, series } }
}

/** The wasm-bindgen CLI has to match the crate in Cargo.lock, so install that version if needed. */
function wasmBindgen() {
  const version = output("cargo", ["pkgid", "--locked", "-p", "wasm-bindgen"]).split("@").pop()
  const matches = (cmd) => {
    try {
      return output(cmd, ["--version"]).endsWith(` ${version}`)
    } catch {
      return false
    }
  }
  if (matches("wasm-bindgen")) return "wasm-bindgen"
  const tools = join(target, "tools")
  const installed = join(tools, "bin/wasm-bindgen")
  if (!matches(installed)) run("cargo", ["install", "wasm-bindgen-cli", "--version", version, "--locked", "--root", tools])
  return installed
}

/**
 * The server's content security policy (ui_shadcn.rs), plus WebAssembly for the demo and the Web
 * Analytics script that Cloudflare adds to each page. It reports to this site's own /cdn-cgi/rum.
 */
function headers() {
  const hashes = [...dashboard.matchAll(/<script>([\s\S]*?)<\/script>/g)].map(([, body]) => ` 'sha256-${createHash("sha256").update(body).digest("base64")}'`)
  const policy = (scripts) =>
    `default-src 'self'; script-src 'self' https://static.cloudflareinsights.com/beacon.min.js/${scripts}; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'`
  return `/*
  X-Content-Type-Options: nosniff
  Referrer-Policy: strict-origin-when-cross-origin
/
  Content-Security-Policy: ${policy("")}
/docs/*
  Content-Security-Policy: ${policy("")}
/demo/*
  Content-Security-Policy: ${policy(` 'wasm-unsafe-eval'${hashes.join("")}`)}
/demo/assets/*
  Cache-Control: public, max-age=31536000, immutable
`
}

/** The dashboard's own routes (src/lib/router.ts), so a reload or a shared link reaches it. */
function redirects() {
  return ["history", "incidents", "incidents/*", "path/*", "speed", "settings", "logs", "logs/*", "report", "docs", "docs/*"].map((r) => `/demo/${r} /demo/ 200\n`).join("")
}

function replaceOnce(text, from, to) {
  if (!text.includes(from)) fail(`the dashboard's index.html has no ${from}`)
  return text.replace(from, () => to)
}

function fail(message) {
  throw new Error(message)
}
