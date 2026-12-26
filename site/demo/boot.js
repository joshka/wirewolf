// Runs before the dashboard and stands in for its server: `fetch`, `EventSource`, and CSV download
// links under /api/v1 are answered in the page by the WebAssembly demo. Nothing is sent anywhere.
import init, { DemoServer } from "./wasm/wirewolf_demo.js"
import { API, handle } from "./api.js"

const listeners = new Set()

const ready = init().then(() => {
  // A link can choose the scene: /demo/?scenario=dns_down
  const demo = new DemoServer(new URLSearchParams(location.search).get("scenario") ?? "isp_outage")
  const every = (ms, step) => setInterval(() => (step(), publish(demo)), ms)
  every(DemoServer.tick_ms(), () => demo.tick())
  every(DemoServer.speed_step_ms(), () => demo.step_speed())
  return demo
})

function publish(demo) {
  for (const { type, data } of JSON.parse(demo.drain())) {
    for (const l of listeners) l.dispatchEvent(new MessageEvent(type, { data: JSON.stringify(data) }))
  }
}

const isApi = (url) => url.origin === location.origin && url.pathname.startsWith(`${API}/`)

const realFetch = window.fetch.bind(window)
window.fetch = async (input, options = {}) => {
  const url = new URL(input instanceof Request ? input.url : input, location.href)
  if (!isApi(url)) return realFetch(input, options)
  const demo = await ready
  const { status, type, body } = handle(demo, options.method ?? "GET", url, options.body)
  publish(demo)
  return new Response(body ?? null, { status, headers: type ? { "content-type": type } : {} })
}

window.EventSource = class extends EventTarget {
  static CONNECTING = 0
  static OPEN = 1
  static CLOSED = 2
  readyState = 0

  constructor() {
    super()
    ready.then(
      (demo) => {
        if (this.readyState === 2) return
        this.readyState = 1
        listeners.add(this)
        this.onopen?.(new Event("open"))
        this.dispatchEvent(new MessageEvent("snapshot", { data: demo.now() }))
      },
      (error) => {
        console.error("wirewolf: the demo didn't start", error)
        this.readyState = 2
        this.onerror?.(new Event("error"))
      },
    )
  }

  close() {
    this.readyState = 2
    listeners.delete(this)
  }
}

// The dashboard's CSV links point at the server, so save the file from here instead.
document.addEventListener("click", async (event) => {
  const link = event.target instanceof Element ? event.target.closest("a[download]") : null
  if (!link || !isApi(new URL(link.href))) return
  event.preventDefault()
  const response = await window.fetch(link.href)
  const saved = document.createElement("a")
  saved.href = URL.createObjectURL(await response.blob())
  saved.download = `wirewolf-${new URL(link.href).pathname.split("/").pop()}`
  saved.click()
  setTimeout(() => URL.revokeObjectURL(saved.href), 10_000)
})
