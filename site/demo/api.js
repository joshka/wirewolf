// Answers the dashboard's requests (docs/api.md) from the WebAssembly demo. No browser globals
// here, so the tests run it under Node.

export const API = "/api/v1"

// The dashboard hides what a visitor can't do. Everything the demo has is allowed.
const SESSION = JSON.stringify({ methods: [], user: null, can_write: true, reads_require_login: false, csrf: null, login_url: null, logout_url: null })

const json = (body) => (body == null ? { status: 404 } : { status: 200, type: "application/json", body })
const text = (body) => (body == null ? { status: 404 } : { status: 200, type: "text/plain; charset=utf-8", body })
const csv = (body) => ({ status: 200, type: "text/csv; charset=utf-8", body })

/** @returns {{status: number, type?: string, body?: string}} */
export function handle(demo, method, url, body) {
  const path = url.pathname.slice(API.length)
  const get = (key) => url.searchParams.get(key) ?? undefined
  const window = () => [get("hop"), get("since"), get("until")]

  if (method === "POST") {
    if (path === "/speed/run") return { status: demo.run_speed() ? 202 : 409 }
    if (path === "/demo/scenario") return { status: demo.set_scenario(JSON.parse(body).id) ? 202 : 422 }
    return { status: 404 }
  }
  if (method !== "GET") return { status: 404 }

  if (path.startsWith("/incidents/")) return json(demo.incident(decodeURIComponent(path.slice("/incidents/".length))))
  switch (path) {
    case "/session":
      return json(SESSION)
    case "/meta":
      return json(demo.meta())
    case "/now":
      return json(demo.now())
    case "/config":
      return json(demo.config())
    case "/history":
      return json(demo.history(...window()))
    case "/speed":
      return json(demo.speed())
    case "/incidents":
      return json(demo.incidents())
    case "/activity":
      return json(demo.activity())
    case "/brief/prompt":
      return text(demo.prompt(get("incident"), get("redact") !== "false"))
    case "/export/history.csv":
      return csv(demo.history_csv(...window()))
    case "/export/incidents.csv":
      return csv(demo.incidents_csv())
    case "/export/speed.csv":
      return csv(demo.speed_csv())
    default:
      return { status: 404 }
  }
}
