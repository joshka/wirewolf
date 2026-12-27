import type { Verdict } from "@/lib/api"

/**
 * The part of the docs that explains each thing in the dashboard: `page#heading`. A test checks
 * that they all exist, so renaming a heading can't leave a dead link here.
 */
export const HELP = {
  now: "dashboard#now",
  hop: "dashboard#one-hop",
  history: "dashboard#history",
  incidents: "incidents",
  incident: "incidents#looking-at-one-incident",
  report: "incidents#the-connection-report",
  speed: "speed-tests",
  logs: "logs",
  askAi: "ask-ai",
  settings: "configuration",
  signIn: "sign-in",
  targets: "configuration#targets",
  probing: "how-it-works#the-path",
  incidentRules: "incidents#what-opens-an-incident",
  thresholds: "configuration#thresholds",
  notifications: "notifications",
  logFilter: "logs#seeing-more-detail",
  checks: "configuration#what-wirewolf-checks",
  server: "configuration#how-long-history-is-kept",
  macApp: "mac-app",
} as const

/** What each verdict means and what to try, for the headline on Now and on an incident. */
export const VERDICT_HELP = {
  noNetwork: "verdicts#no-network-connection",
  port: "verdicts#port-or-cable",
  router: "verdicts#cant-reach-the-router",
  local: "verdicts#wi-fi-and-local-network",
  provider: "verdicts#provider-down",
  internet: "verdicts#internet-unreachable",
  slow: "verdicts#slow-or-lossy-internet",
  family: "verdicts#only-ipv6-or-ipv4-is-broken",
  dns: "verdicts#dns-is-failing",
  slowDns: "verdicts#name-lookups-are-slow",
  portal: "verdicts#login-page-or-proxy",
  web: "verdicts#slow-websites",
  target: "verdicts#a-target-is-failing",
  macos: "verdicts#macos-is-blocking-access",
  other: "verdicts",
} as const

/** The section about a verdict, or null when there's nothing to explain. */
export function verdictHelp(v: Pick<Verdict, "severity" | "headline" | "blame" | "pattern">): string | null {
  if (v.severity === "healthy" || v.severity === "unknown") return null
  const down = v.severity === "down"
  if (v.headline.startsWith("macOS is blocking")) return VERDICT_HELP.macos
  if (v.blame?.startsWith("target:")) return VERDICT_HELP.target
  switch (v.pattern) {
    case "port_link":
      return VERDICT_HELP.port
    case "ipv6_broken":
    case "ipv4_broken":
      return VERDICT_HELP.family
  }
  switch (v.blame) {
    case "host":
      return down ? VERDICT_HELP.noNetwork : VERDICT_HELP.local
    case "gateway":
      return down ? VERDICT_HELP.router : VERDICT_HELP.local
    case "isp":
      return down ? VERDICT_HELP.provider : VERDICT_HELP.slow
    case "internet":
      return down ? VERDICT_HELP.internet : VERDICT_HELP.slow
    case "dns":
      return down ? VERDICT_HELP.dns : VERDICT_HELP.slowDns
    case "web":
      return down ? VERDICT_HELP.portal : VERDICT_HELP.web
    default:
      return VERDICT_HELP.other
  }
}
