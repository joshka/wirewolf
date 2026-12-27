// Checks the built demo answers what the dashboard asks for. Run `node build.mjs` first.
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { join } from "node:path"
import { test } from "node:test"
import { handle } from "../demo/api.js"

const dist = join(import.meta.dirname, "../dist")
const { default: init, DemoServer } = await import(join(dist, "demo/wasm/wirewolf_demo.js"))
await init({ module_or_path: readFileSync(join(dist, "demo/wasm/wirewolf_demo_bg.wasm")) })

const call = (demo, method, path, body) => handle(demo, method, new URL(`http://x/api/v1${path}`), body && JSON.stringify(body))
const get = (demo, path) => {
  const res = call(demo, "GET", path)
  assert.equal(res.status, 200, path)
  return res.type === "application/json" ? JSON.parse(res.body) : res.body
}

test("serves everything the dashboard reads", () => {
  const demo = new DemoServer("isp_outage")
  assert.equal(get(demo, "/meta").mode, "demo")
  assert.equal(get(demo, "/now").verdict.blame, "isp")
  assert.equal(get(demo, "/session").can_write, true)
  assert.ok(get(demo, "/config").config)
  assert.equal(get(demo, "/speed").length, 24)
  assert.ok(Array.isArray(get(demo, "/activity")))
  assert.equal(get(demo, "/incidents/inc-past-4").blame, "isp")
  assert.match(get(demo, "/brief/prompt?incident=inc-past-4"), /<brief>/)
  assert.equal(call(demo, "GET", "/incidents/nope").status, 404)
  assert.equal(call(demo, "GET", "/logs").status, 404)
})

test("filters history by hop and time", () => {
  const demo = new DemoServer("healthy")
  const since = new Date(Date.now() - 3_600_000).toISOString()
  const samples = get(demo, `/history?hop=isp&since=${since}`)
  assert.ok(samples.length > 50 && samples.length < 70, `${samples.length} samples`)
  assert.ok(samples.every((s) => s.hop === "isp" && s.at >= since))
})

test("switches scenario and reports it as events", () => {
  const demo = new DemoServer("healthy")
  assert.equal(call(demo, "POST", "/demo/scenario", { id: "dns_down" }).status, 202)
  assert.equal(call(demo, "POST", "/demo/scenario", { id: "nope" }).status, 422)
  assert.equal(get(demo, "/now").verdict.blame, "dns")
  const events = JSON.parse(demo.drain())
  assert.ok(events.some((e) => e.type === "snapshot" && e.data.verdict.blame === "dns"))
  assert.deepEqual(JSON.parse(demo.drain()), [])
})

test("runs one speed test at a time", () => {
  const demo = new DemoServer("healthy")
  assert.equal(call(demo, "POST", "/speed/run").status, 202)
  assert.equal(call(demo, "POST", "/speed/run").status, 409)
  for (let i = 0; i < 30; i++) demo.step_speed()
  assert.equal(get(demo, "/speed").filter((r) => r.state === "complete").length, 25)
})

test("exports CSV", () => {
  const demo = new DemoServer("healthy")
  assert.match(get(demo, "/export/history.csv?hop=isp"), /^at,hop,status/)
  assert.match(get(demo, "/export/incidents.csv"), /\ninc-past-4,/)
  assert.match(get(demo, "/export/speed.csv"), /^id,started/)
})

test("the home page is filled in", () => {
  const html = readFileSync(join(dist, "index.html"), "utf8")
  assert.doesNotMatch(html, /\{\{|undefined/)
  assert.equal(html.match(/href="\/demo\/incidents\//g).length, 6)
})

test("the docs are plain pages whose links work", () => {
  const read = (path) => readFileSync(join(dist, path, "index.html"), "utf8")
  const pages = [...readFileSync(join(dist, "sitemap.xml"), "utf8").matchAll(/<loc>https:\/\/[^/]+(\/docs\/[^<]*)<\/loc>/g)].map((m) => m[1])
  assert.ok(pages.length > 15, `${pages.length} pages`)
  for (const page of pages) {
    const html = read(page)
    assert.doesNotMatch(html, /\{\{\w+\}\}|<script/, page)
    for (const [, path] of html.matchAll(/href="(\/docs\/[^"#]*)/g)) assert.ok(pages.includes(path), `${page} links to ${path}`)
  }
  assert.match(readFileSync(join(dist, "index.html"), "utf8"), /href="\/docs\/"/)
})
