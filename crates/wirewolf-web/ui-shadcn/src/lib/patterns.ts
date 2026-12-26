import type { Hop, Incident, Pattern } from "./api"

/** Whose problem a pattern is, as far as wirewolf can tell. */
export type Side = "yours" | "provider" | "unsure"

export interface PatternInfo {
  /** The chip text. */
  label: string
  /** What happens, in a few words. */
  what: string
  side: Side
  /** Whose side, worded for the reader. */
  sideLabel: string
  /** What wirewolf can't see about this pattern, when that matters to the conclusion. */
  unseen?: string
}

export const PATTERNS: Record<Pattern, PatternInfo> = {
  ipv6_broken: {
    label: "IPv6 only",
    what: "IPv6 breaks, IPv4 keeps working",
    side: "provider",
    sideLabel: "Provider (or router)",
    unseen: "wirewolf tests three services, so it can't tell whether the router or the provider dropped IPv6.",
  },
  ipv4_broken: {
    label: "IPv4 only",
    what: "IPv4 breaks, IPv6 keeps working",
    side: "provider",
    sideLabel: "Provider (or router)",
    unseen: "wirewolf tests three services, so it can't tell whether the router or the provider dropped IPv4.",
  },
  dns_only: {
    label: "DNS only",
    what: "Name lookups fail or are slow, the internet answers by IP",
    side: "unsure",
    sideLabel: "Router or provider DNS",
    unseen: "wirewolf can't see where your router sends lookups, so it can't tell the router's DNS from your provider's.",
  },
  wifi_local: { label: "Wi-Fi / LAN", what: "Loss or delay before the router", side: "yours", sideLabel: "Yours" },
  isp_down: { label: "ISP down", what: "Nothing answers past the router", side: "provider", sideLabel: "Provider" },
  internet_down: { label: "Internet down", what: "The provider answers, no internet service does", side: "provider", sideLabel: "Provider" },
  portal: { label: "Login page", what: "Web requests are intercepted", side: "yours", sideLabel: "This network" },
  congestion: { label: "Slow internet", what: "Slow or lossy past the router", side: "provider", sideLabel: "Provider" },
  port_link: { label: "Port / cable", what: "This machine's port or cable", side: "yours", sideLabel: "Yours" },
  other: { label: "Other", what: "Doesn't match a known pattern", side: "unsure", sideLabel: "—" },
}

/** The info for an incident's or verdict's pattern; unknown or missing ones read as "other". */
export const patternInfo = (p: Pattern | null | undefined): PatternInfo => (p && PATTERNS[p]) || PATTERNS.other

/** Incidents of one pattern, newest first. */
export interface PatternGroup {
  pattern: Pattern
  incidents: Incident[]
  /** Milliseconds, counting an ongoing incident up to `now`. */
  total: number
}

/** Groups incidents by pattern, most total time first. Old incidents without one go to "other". */
export function groupByPattern(incidents: Incident[], now: number, from = -Infinity): PatternGroup[] {
  const groups = new Map<Pattern, PatternGroup>()
  for (const i of incidents) {
    const pattern = i.pattern && i.pattern in PATTERNS ? i.pattern : "other"
    const g = groups.get(pattern) ?? { pattern, incidents: [], total: 0 }
    const end = i.ended ? new Date(i.ended).getTime() : now
    g.total += Math.max(0, Math.min(end, now) - Math.max(new Date(i.started).getTime(), from))
    g.incidents.push(i)
    groups.set(pattern, g)
  }
  for (const g of groups.values()) g.incidents.sort((a, b) => b.started.localeCompare(a.started))
  return [...groups.values()].sort((a, b) => b.total - a.total || b.incidents.length - a.incidents.length)
}

/** One cell of the "what works" grid: a target or resolver, and how it answered. */
export interface WorksCell {
  ok: boolean
  text: string
}

export interface WorksGrid {
  columns: string[]
  rows: { label: string; cells: WorksCell[] }[]
}

const cell = (status: string | undefined, rtt: number | null | undefined, fail: string): WorksCell =>
  status === "pass" || status === "warn" ? { ok: true, text: rtt != null ? `${rtt < 10 ? rtt.toFixed(1) : Math.round(rtt)} ms` : "ok" } : { ok: false, text: fail }

/**
 * The evidence behind a partial break, as a grid: each internet service over IPv4 and IPv6, or
 * each resolver. `null` when the hop's checks don't support one.
 */
export function worksGrid(pattern: Pattern | null | undefined, hop: Hop | undefined): WorksGrid | null {
  if (!hop) return null
  if (pattern === "ipv6_broken" || pattern === "ipv4_broken") {
    const names = [...new Set(hop.checks.filter((c) => / v[46]$/.test(c.name)).map((c) => c.name.replace(/ v[46]$/, "")))]
    if (names.length === 0) return null
    const row = (family: "v4" | "v6", label: string) => ({
      label,
      cells: names.map((n) => {
        const c = hop.checks.find((c) => c.name === `${n} ${family}`)
        return cell(c?.status, c?.rtt_ms, "timed out")
      }),
    })
    return { columns: names, rows: [row("v4", "IPv4"), row("v6", "IPv6")] }
  }
  if (pattern === "dns_only") {
    const checks = hop.checks.filter((c) => c.status !== "skip")
    if (checks.length < 2) return null
    return {
      columns: ["Answer"],
      rows: checks.map((c) => ({
        label: c.name.startsWith("System") ? `${c.name} (${hop.target ?? "system"})` : c.name,
        cells: [cell(c.status, c.rtt_ms, c.status === "fail" ? "no answer" : "wrong answer")],
      })),
    }
  }
  return null
}

/** The internet hop's key number when one address family is broken: "IPv4 ok · IPv6 down". */
export function familySplit(hop: Hop): string | null {
  const m = /^IPv([46]) broken/.exec(hop.summary)
  if (!m) return null
  return m[1] === "6" ? "IPv4 ok · IPv6 down" : "IPv4 down · IPv6 ok"
}
