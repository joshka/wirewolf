import { useEffect, useState } from "react"
import { ClipboardCopy, Printer } from "lucide-react"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { PageHeader } from "@/components/page-header"
import { SeverityPill } from "@/components/status"
import { UptimeStrip } from "@/components/uptime"
import { useNow } from "@/components/time"
import { api, type Config, type Incident } from "@/lib/api"
import { copyText } from "@/lib/clipboard"
import { duration, mbps } from "@/lib/format"
import { useLive } from "@/lib/live"
import { methodology, periodReport, periodReportText } from "@/lib/report"
import { href, onLinkClick } from "@/lib/router"
import { PatternChip } from "@/components/pattern"
import { patternInfo, type PatternGroup } from "@/lib/patterns"
import { HELP } from "@/lib/help"

const PERIODS = { "7": "7 days", "30": "30 days" } as const
type Period = keyof typeof PERIODS

const msSpan = (v: number) => duration(new Date(0).toISOString(), new Date(v).toISOString())
const when = (t: string | number) => new Date(t).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })

/**
 * A printable summary of the connection over a period, for sending to an ISP: outages on their
 * side first (blamed on the ISP or internet hop), then speed against the plan, then everything
 * else. "Copy as text" gives the same summary for an email or a support chat.
 */
export function ReportView() {
  const [period, setPeriod] = useState<Period>("30")
  const incidents = useLive((s) => s.incidents)
  const runs = useLive((s) => s.speedRuns)
  const plan = useLive((s) => s.plan)
  const meta = useLive((s) => s.meta)
  const snapshot = useLive((s) => s.snapshot)
  const config = useConfig()
  const now = useNow(60_000)
  const days = Number(period)
  const r = periodReport(incidents, runs, plan, now, days)
  const method = methodology(config, snapshot)
  const share = (v: number | null, p: number | null) => (v != null && p != null ? ` · ${Math.round((v / p) * 100)}% of plan` : "")
  usePrintInLight()
  const copy = async () => {
    await copyText(periodReportText(r, plan, meta, method))
    toast.success("Report copied", { description: "Paste it into an email or your ISP's support chat." })
  }
  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title="Connection report"
        help={HELP.report}
        description={`${when(r.from)} to ${when(r.to)}${meta ? ` · wirewolf ${meta.version} on ${meta.host}` : ""}`}
      >
        <div className="flex flex-wrap items-center gap-2 print:hidden">
          <ToggleGroup variant="segmented" size="sm" value={[period]} onValueChange={(v) => v[0] && setPeriod(v[0] as Period)} aria-label="Period">
            {(Object.keys(PERIODS) as Period[]).map((p) => (
              <ToggleGroupItem key={p} value={p} className="px-3">
                {PERIODS[p]}
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
          <Button variant="outline" size="sm" onClick={copy}>
            <ClipboardCopy aria-hidden />
            Copy as text
          </Button>
          <Button size="sm" onClick={() => window.print()}>
            <Printer aria-hidden />
            Print
          </Button>
        </div>
      </PageHeader>

      <dl className="grid gap-4 sm:grid-cols-3">
        <Stat
          label="Provider-side outages"
          value={String(r.provider.length - r.providerPartial.length)}
          detail={`${r.providerDown > 0 ? `${msSpan(r.providerDown)} fully down` : "no downtime"}${
            r.providerPartial.length > 0 ? ` · plus ${r.providerPartial.length} partial, ${msSpan(r.providerPartialTime)}` : ""
          }`}
        />
        <Stat
          label="All incidents"
          value={String(r.incidents.length)}
          detail={r.down + r.degraded > 0 ? `${msSpan(r.down)} down · ${msSpan(r.degraded)} degraded` : "no downtime"}
        />
        <Stat
          label="Median speed"
          value={r.tests.length ? `${Math.round(r.medianDown ?? 0)} / ${Math.round(r.medianUp ?? 0)} Mbps` : "—"}
          detail={
            r.tests.length
              ? `down / up over ${r.tests.length} tests${share(r.medianDown, plan.down)}${plan.down != null || plan.up != null ? ` · ${r.underPlan} under 80%` : ""}`
              : "no speed tests in this period"
          }
        />
      </dl>

      {r.tests.length > 0 && (
        <dl className="grid gap-4 sm:grid-cols-3">
          <Stat
            label="Peak hours · weekdays 7–11 pm"
            value={r.peak.tests ? `${Math.round(r.peak.medianDown ?? 0)} / ${Math.round(r.peak.medianUp ?? 0)} Mbps` : "—"}
            detail={r.peak.tests ? `median over ${r.peak.tests} ${r.peak.tests === 1 ? "test" : "tests"}${share(r.peak.medianDown, plan.down)}` : "no tests in peak hours yet"}
          />
          <Stat
            label="Other times"
            value={r.offPeak.tests ? `${Math.round(r.offPeak.medianDown ?? 0)} / ${Math.round(r.offPeak.medianUp ?? 0)} Mbps` : "—"}
            detail={r.offPeak.tests ? `median over ${r.offPeak.tests} ${r.offPeak.tests === 1 ? "test" : "tests"}${share(r.offPeak.medianDown, plan.down)}` : "no tests outside peak hours yet"}
          />
          <Stat label="Speed 80% of tests reached" value={`${mbps(r.p20Down)} / ${mbps(r.p20Up)}`} detail={`down / up · the 20th percentile${share(r.p20Down, plan.down)}`} />
        </dl>
      )}

      {r.patterns.length > 0 && <PatternTable groups={r.patterns} />}

      <UptimeStrip incidents={incidents} since={meta?.monitoring_since} now={now} days={days} />

      <IncidentTable
        title="Outages on the provider's side"
        empty="None. Every problem in this period was on your own network, or there were none."
        incidents={r.provider}
        to={r.to}
      />
      <IncidentTable
        title="Everything else"
        empty="Nothing else."
        incidents={r.incidents.filter((i) => !r.provider.includes(i))}
        to={r.to}
      />

      <section className="flex flex-col gap-2">
        <h2 className="text-sm font-medium">How this was measured</h2>
        <p className="max-w-prose text-sm text-muted-foreground">{method.join(" ")}</p>
      </section>

      <p className="text-xs text-muted-foreground">
        Provider-side means wirewolf blamed the ISP's network or the internet beyond it; the router, Wi-Fi, DNS, and web checks
        count as your side. A partial outage is one where the connection mostly worked, such as IPv6 failing while IPv4 worked.
        Each incident keeps the evidence from its worst moment on its own page.
      </p>
    </div>
  )
}

/** The effective config, for the methodology text. `null` until it loads or if it can't. */
function useConfig(): Config | null {
  const [config, setConfig] = useState<Config | null>(null)
  useEffect(() => {
    let live = true
    api
      .config()
      .then((v) => live && v && setConfig(v.config))
      .catch(() => {})
    return () => {
      live = false
    }
  }, [])
  return config
}

/**
 * Prints in the light theme. Browsers drop background colours when printing, so the dark
 * theme's light text would come out pale grey on white paper.
 */
function usePrintInLight() {
  useEffect(() => {
    const root = document.documentElement
    let wasDark = false
    const before = () => {
      wasDark = root.classList.contains("dark")
      root.classList.remove("dark")
    }
    const after = () => wasDark && root.classList.add("dark")
    window.addEventListener("beforeprint", before)
    window.addEventListener("afterprint", after)
    return () => {
      window.removeEventListener("beforeprint", before)
      window.removeEventListener("afterprint", after)
    }
  }, [])
}

function Stat({ label, value, detail }: { label: string; value: string; detail: string }) {
  return (
    <div className="border-l pl-3">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="mt-1 text-2xl font-semibold tracking-tight tabular-nums">{value}</dd>
      <dd className="text-xs text-muted-foreground">{detail}</dd>
    </div>
  )
}

/**
 * The patterns behind the period's incidents, so a support agent sees "IPv6 broke 3 times" before
 * the list. Where wirewolf can't tell whose side a pattern is, the row says what it can't see.
 */
function PatternTable({ groups }: { groups: PatternGroup[] }) {
  return (
    <section className="flex flex-col gap-2">
      <h2 className="text-sm font-medium">What kept going wrong</h2>
      <Table className="md:table-fixed">
        <TableHeader>
          <TableRow>
            <TableHead className="md:w-36">Pattern</TableHead>
            <TableHead className="w-16 text-right">Times</TableHead>
            <TableHead className="w-24 text-right">Total</TableHead>
            <TableHead className="hidden md:table-cell md:w-48">Whose side</TableHead>
            <TableHead className="hidden md:table-cell">What it means</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody className="tabular-nums">
          {groups.map((g) => {
            const info = patternInfo(g.pattern)
            const worst = g.incidents.some((i) => i.severity === "down") ? "down" : "degraded"
            return (
              <TableRow key={g.pattern}>
                <TableCell className="align-top">
                  <PatternChip pattern={g.pattern} severity={worst} />
                </TableCell>
                <TableCell className="text-right align-top">{g.incidents.length}</TableCell>
                <TableCell className="text-right align-top">{msSpan(g.total)}</TableCell>
                <TableCell className="hidden align-top whitespace-normal md:table-cell">{info.sideLabel}</TableCell>
                <TableCell className="hidden align-top whitespace-normal text-muted-foreground md:table-cell">
                  {info.what}
                  {info.unseen && <span className="mt-0.5 block text-xs">Can't see: {info.unseen}</span>}
                </TableCell>
              </TableRow>
            )
          })}
        </TableBody>
      </Table>
    </section>
  )
}

function IncidentTable({ title, empty, incidents, to }: { title: string; empty: string; incidents: Incident[]; to: number }) {
  return (
    <section className="flex flex-col gap-2">
      <h2 className="text-sm font-medium">{title}</h2>
      {incidents.length === 0 ? (
        <p className="text-sm text-muted-foreground">{empty}</p>
      ) : (
        // Fixed widths from md up, so the two tables line up with each other. Phones drop the
        // last column and put the headline under the date instead.
        <Table className="md:table-fixed">
          <TableHeader>
            <TableRow>
              <TableHead className="md:w-48">Started</TableHead>
              <TableHead className="md:w-32">Duration</TableHead>
              <TableHead className="md:w-32">Severity</TableHead>
              <TableHead className="hidden md:table-cell md:w-36">Pattern</TableHead>
              <TableHead className="hidden md:table-cell">What happened</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody className="tabular-nums">
            {incidents.map((i) => (
              <TableRow key={i.id}>
                <TableCell className="whitespace-normal align-top md:align-middle">
                  {when(i.started)}
                  <a href={href({ name: "incident", id: i.id })} onClick={onLinkClick} className="mt-0.5 block text-pretty text-muted-foreground hover:underline md:hidden">
                    {i.headline}
                  </a>
                </TableCell>
                <TableCell className="align-top md:align-middle">
                  {duration(i.started, i.ended, to)}
                  {!i.ended && " (ongoing)"}
                </TableCell>
                <TableCell className="align-top md:align-middle">
                  <SeverityPill severity={i.severity} />
                </TableCell>
                <TableCell className="hidden md:table-cell">
                  <PatternChip pattern={i.pattern} severity={i.severity} />
                </TableCell>
                <TableCell className="hidden whitespace-normal md:table-cell">
                  <a href={href({ name: "incident", id: i.id })} onClick={onLinkClick} className="hover:underline">
                    {i.headline}
                  </a>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
    </section>
  )
}
