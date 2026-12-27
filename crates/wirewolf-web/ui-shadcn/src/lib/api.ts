// Wire types for the wirewolf API v1 (docs/api.md, crates/wirewolf-core/src/model.rs).

import { currentSession } from "@/lib/session"

export type Status = "pass" | "warn" | "fail" | "skip" | "not_applicable" | "pending"
export type Severity = "healthy" | "degraded" | "down" | "unknown"
export type Confidence = "low" | "medium" | "high"
/** `target` is UI-only: a user target shown as a hop (see `lib/targets.ts`). */
export type HopKind = "host" | "gateway" | "isp" | "internet" | "dns" | "web" | "target"
export type BloatGrade = "A+" | "A" | "B" | "C" | "D" | "F"

export interface Metrics {
  rtt_ms: number | null
  jitter_ms: number | null
  loss_pct: number | null
  /** How the probe burst spread around the median `rtt_ms` (1.10). Absent when unknown. */
  rtt_min_ms?: number
  rtt_p10_ms?: number
  rtt_p25_ms?: number
  rtt_p75_ms?: number
  rtt_p90_ms?: number
  rtt_p95_ms?: number
  rtt_max_ms?: number
  sent?: number
}

export interface Hop {
  id: string
  kind: HopKind
  label: string
  target: string | null
  status: Status
  summary: string
  metrics: Metrics
  evidence: { key: string; value: string }[]
  checks: { name: string; status: Status; detail: string; rtt_ms: number | null }[]
  /** Physical ports, on the host hop only (API 1.6; missing from older servers). */
  interfaces?: Interface[]
  /** Risks that aren't faults; they never change the status (API 1.13; missing from older servers). */
  notes?: Note[]
}

/** A possible risk in how a hop is set up, as opposed to a measured problem (API 1.13). */
export interface Note {
  name: string
  summary: string
  detail: string
  hint: string | null
}

/** A physical network port on the host (API 1.6). */
export interface Interface {
  name: string
  /** The bridge holding the addresses, for example Synology's `ovs_eth0`. */
  via: string | null
  default_route: boolean
  /** A cable (or Wi-Fi association) is connected. */
  link: boolean
  wireless: boolean
  speed_mbps: number | null
  duplex: "full" | "half" | null
  addresses: string[]
  rx_errors: number | null
  tx_errors: number | null
  rx_dropped: number | null
  tx_dropped: number | null
  carrier_changes: number | null
}

export interface Verdict {
  severity: Severity
  headline: string
  detail: string
  blame: string | null
  confidence: Confidence
  fix_hint: string | null
  method: string
  /** 1.8; absent from older servers. */
  bottom_line?: string | null
  confidence_reason?: string | null
  steps?: Step[]
  held_cycles?: number | null
  /** The kind of problem, when it matches a known one (1.12). */
  pattern?: Pattern | null
}

/** A known kind of problem (1.12). Treat any other value as "other". */
export type Pattern =
  | "ipv6_broken"
  | "ipv4_broken"
  | "dns_only"
  | "wifi_local"
  | "isp_down"
  | "internet_down"
  | "portal"
  | "congestion"
  | "port_link"
  | "other"

/** One check behind a verdict (1.8). */
export interface Step {
  hop: string
  status: Status
  role: "cause" | "collateral" | "excused" | "pass" | "skipped"
  question: string
  subject: string | null
  did: string
  saw: string
  limit: string | null
  means: string
}

export interface Snapshot {
  at: string
  verdict: Verdict
  hops: Hop[]
  open_incident: string | null
  /** User targets from `[[targets]]` (API 1.1; missing from older servers). */
  targets?: Target[]
}

export interface Target {
  /** `target:<slug>`; also the history series id. */
  id: string
  name: string
  check: string
  kind: "tcp" | "http" | "https" | "ping" | "dns" | string
  critical: boolean
  status: Status
  detail: string
  rtt_ms: number | null
  loss_pct: number | null
}

export type ConfigSource = "default" | "file" | "env" | "flag"

export interface Limits {
  rtt_warn_ms: number
  jitter_warn_ms: number
  loss_warn_pct: number
}

export interface UserTargetConfig {
  name: string
  check: string
  critical: boolean
  verify_tls: boolean
}

/** `wirewolf.toml` as JSON. Durations are strings such as `"30s"`. */
export interface Config {
  server: { listen: string; allowed_hosts: string[] }
  probe: { interval: string; ipv6: "auto" | "on" | "off"; path_mtu: boolean }
  internet: { port: number; icmp: boolean; targets: { name: string; v4: string | null; v6: string | null }[] }
  dns: {
    system: boolean
    resolvers: { name: string; address: string }[]
    queries: { name: string; expect: string[] }[]
    record_types: ("A" | "AAAA")[]
  }
  web: { captive_portal: string; tls_host: string; sites: string[] }
  thresholds: Record<"gateway" | "isp" | "internet" | "dns" | "targets", Limits>
  incidents: { open_after: number; close_after: number }
  notify?: { ntfy: string; ntfy_token: string; webhook: string; min_severity: "degraded" | "down"; resolved: boolean }
  speed: { backend: string; interval: string; server: string; streams: number; duration: string; plan_down_mbps?: number; plan_up_mbps?: number }
  /** Older servers have only `db` and `retention`. */
  storage: { db: string; retention: string; hourly_retention?: string; daily_retention?: string; incident_detail?: boolean }
  /** Server log filter (1.6). */
  log?: { filter: string }
  targets: UserTargetConfig[]
  [section: string]: unknown
}

/** `GET /config`: the effective `wirewolf.toml`, as JSON. */
export interface ConfigView {
  path: string | null
  config: Config
  sources: Record<string, ConfigSource>
  /** `PUT /config` accepts edits (1.2). */
  editable?: boolean
  /** Where edits are written (1.2). */
  save_path?: string | null
  /** Settings that only change on restart (1.2). */
  restart_keys?: string[]
  /** The built-in defaults, same shape as `config` (1.4). */
  defaults?: Config
}

/** One rejected setting from `PUT /config`. `key` is a dotted path; `""` is the whole config. */
export interface FieldError {
  key: string
  message: string
}

export type SaveResult = { ok: true; view: ConfigView } | { ok: false; status: number; errors: FieldError[] }

export interface Sample extends Metrics {
  at: string
  hop: string
  status: Status
  /** Set on an hourly summary of every sample from `at` for this many seconds (1.11). */
  span_s?: number
}

export interface SpeedRun {
  id: string
  started: string
  state: "running" | "complete" | "failed"
  backend: string
  server: string | null
  down_mbps: number | null
  up_mbps: number | null
  idle_latency_ms: number | null
  loaded_latency_ms: number | null
  bloat: BloatGrade | null
  bytes_used: number | null
  progress: number | null
  error: string | null
}

export interface Incident {
  id: string
  started: string
  ended: string | null
  severity: Severity
  headline: string
  blame: string | null
  evidence: Snapshot
  /** The verdict's pattern at the worst point (1.12). */
  pattern?: Pattern | null
}

export interface Meta {
  version: string
  api_version: string
  mode: "demo" | "live" | string
  host: string
  scenarios: { id: string; name: string; description: string }[]
  scenario: string | null
  /** A random id for this install (1.9). */
  instance?: string | null
  /** The oldest measurement kept (API 1.7; missing from older servers). */
  monitoring_since?: string | null
}

export type ActivityKind = "verdict" | "incident" | "speed" | "config" | "auth" | "probe"

/** One entry in the activity timeline (1.6). */
export interface Activity {
  id: number
  at: string
  kind: ActivityKind | string
  message: string
  /** The incident or speed run it's about. */
  subject: string | null
  /** Who did it; only sent to visitors who can write. */
  actor: string | null
}

/** One server log line (1.6). */
export interface LogLine {
  seq: number
  at: string
  level: "error" | "warn" | "info" | "debug" | "trace" | string
  target: string
  message: string
}

export interface LogsPage {
  filter: string
  capacity: number
  lines: LogLine[]
}

export type FilterResult = { ok: true; filter: string; saved: boolean } | { ok: false; status: number; message: string }

/** `GET /session`: who is signed in and what they may do. */
export interface Session {
  /** `oidc`, `header`; empty when the server has no sign-in configured. */
  methods: string[]
  user: { id: string; name: string | null; email: string | null; via: string } | null
  can_write: boolean
  reads_require_login: boolean
  /** Sent as `X-Wirewolf-CSRF` on writes. */
  csrf: string | null
  login_url: string | null
  logout_url: string | null
}

const BASE = "/api/v1"

async function get<T>(path: string): Promise<T | null> {
  const res = await fetch(BASE + path)
  if (res.status === 204 || res.status === 404) return null
  if (!res.ok) throw new Error(`GET ${path}: ${res.status}`)
  return res.json() as Promise<T>
}

async function post(path: string, body?: unknown): Promise<number> {
  const headers: Record<string, string> = {}
  if (body !== undefined) headers["content-type"] = "application/json"
  const csrf = currentSession()?.csrf
  if (csrf) headers["x-wirewolf-csrf"] = csrf
  const res = await fetch(BASE + path, {
    method: "POST",
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  return res.status
}

async function putConfig(config: Config, csrf?: string | null): Promise<SaveResult> {
  const headers: Record<string, string> = { "content-type": "application/json" }
  if (csrf) headers["x-wirewolf-csrf"] = csrf
  const res = await fetch(BASE + "/config", { method: "PUT", headers, body: JSON.stringify(config) })
  if (res.ok) return { ok: true, view: (await res.json()) as ConfigView }
  const body = (await res.json().catch(() => null)) as { errors?: FieldError[] } | null
  const fallback = res.status === 403 ? "You can't change settings on this server." : `Saving failed (${res.status}).`
  return { ok: false, status: res.status, errors: body?.errors ?? [{ key: "", message: fallback }] }
}

export type SpeedBackend = "cloudflare" | "ookla"

export const api = {
  meta: () => get<Meta>("/meta"),
  now: () => get<Snapshot>("/now"),
  config: () => get<ConfigView>("/config"),
  saveConfig: putConfig,
  session: () => get<Session>("/session"),
  history: (q: { hop?: string; since?: Date; until?: Date } = {}) => {
    const p = new URLSearchParams()
    if (q.hop) p.set("hop", q.hop)
    if (q.since) p.set("since", q.since.toISOString())
    if (q.until) p.set("until", q.until.toISOString())
    return get<Sample[]>(`/history?${p}`).then((x) => x ?? [])
  },
  speed: () => get<SpeedRun[]>("/speed").then((x) => x ?? []),
  /** `backend` overrides the configured one for this run (API 1.8). */
  runSpeed: (backend?: SpeedBackend) => post("/speed/run", backend ? { backend } : undefined),
  incidents: () => get<Incident[]>("/incidents").then((x) => x ?? []),
  incident: (id: string) => get<Incident>(`/incidents/${encodeURIComponent(id)}`),
  setScenario: (id: string) => post("/demo/scenario", { id }),
  /** Sends a test notification with the saved `[notify]` settings (API 1.7). */
  testNotification: () => post("/notify/test"),
  /** `GET /brief/prompt`: the AI prompt plus brief, as text (1.5). */
  briefPrompt: async (q: { incident?: string; redact?: boolean } = {}) => {
    const p = new URLSearchParams({ redact: String(q.redact ?? true) })
    if (q.incident) p.set("incident", q.incident)
    const res = await fetch(`${BASE}/brief/prompt?${p}`)
    if (!res.ok || res.status === 204) throw new Error(`GET /brief/prompt: ${res.status}`)
    return res.text()
  },
  /** `GET /activity`, newest first (1.6). */
  activity: () => get<Activity[]>("/activity").then((x) => x ?? []),
  /** `GET /logs` (1.6). Throws with status 403 for visitors who can't write. */
  logs: async (): Promise<LogsPage | null> => {
    const res = await fetch(BASE + "/logs")
    if (res.status === 404) return null
    if (!res.ok) throw Object.assign(new Error(`GET /logs: ${res.status}`), { status: res.status })
    return res.json() as Promise<LogsPage>
  },
  /** `PUT /logs/filter` (1.6): applies now, and saves when the server can. */
  setLogFilter: async (filter: string): Promise<FilterResult> => {
    const headers: Record<string, string> = { "content-type": "application/json" }
    const csrf = currentSession()?.csrf
    if (csrf) headers["x-wirewolf-csrf"] = csrf
    const res = await fetch(BASE + "/logs/filter", { method: "PUT", headers, body: JSON.stringify({ filter }) })
    if (res.ok) return { ok: true, ...((await res.json()) as { filter: string; saved: boolean }) }
    const text = await res.text()
    let message = text || `Failed (${res.status})`
    try {
      message = (JSON.parse(text) as { errors: FieldError[] }).errors[0].message
    } catch {
      // plain text
    }
    return { ok: false, status: res.status, message }
  },
  logEventsUrl: `${BASE}/logs/events`,
  eventsUrl: `${BASE}/events`,
}
