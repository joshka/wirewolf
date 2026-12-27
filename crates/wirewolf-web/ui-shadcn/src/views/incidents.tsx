import { lazy, Suspense, useEffect, useState } from "react"
import { ArrowLeft, Check, ClipboardCopy, FileText } from "lucide-react"
import { toast } from "sonner"
import { Button, buttonVariants } from "@/components/ui/button"
import { Card, CardContent } from "@/components/ui/card"
import { Skeleton } from "@/components/ui/skeleton"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { AskAi } from "@/components/ask-ai"
import { SnapshotView } from "@/components/snapshot"
import { SeverityPill } from "@/components/status"
import { RelTime, useNow } from "@/components/time"
import { api, type Incident, type Meta } from "@/lib/api"
import { useLive } from "@/lib/live"
import { absolute, duration } from "@/lib/format"
import { copyText } from "@/lib/clipboard"
import { reportText } from "@/lib/report"
import { href, onLinkClick } from "@/lib/router"
import { cn } from "@/lib/utils"
import { CsvLink, PageHeader } from "@/components/page-header"
import { UptimeStrip } from "@/components/uptime"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { PatternChip } from "@/components/pattern"
import { groupByPattern, patternInfo } from "@/lib/patterns"
import { HELP } from "@/lib/help"
import { HelpIcon } from "@/components/help"

export function IncidentsView() {
  const incidents = useLive((s) => s.incidents)
  const meta = useLive((s) => s.meta)
  const now = useNow(60_000)
  const [view, setView] = useState<View>(readView)
  const choose = (v: View) => {
    setView(v)
    try {
      localStorage.setItem(VIEW_KEY, v)
    } catch {
      // Private windows can refuse storage; the choice just won't stick.
    }
  }
  return (
    <div className="flex flex-col gap-4">
      <PageHeader title="Incidents" help={HELP.incidents} description="Every period the network was degraded or down, open ones first. Each keeps the evidence from its worst moment.">
        <div className="flex flex-wrap gap-2">
          <a href={href({ name: "report" })} onClick={onLinkClick} className={buttonVariants({ variant: "outline", size: "sm" })}>
            <FileText aria-hidden />
            Connection report
          </a>
          <CsvLink what="incidents" />
        </div>
      </PageHeader>
      <UptimeStrip incidents={incidents} since={meta?.monitoring_since} now={now} />
      <ToggleGroup variant="segmented" size="sm" value={[view]} onValueChange={(v) => v[0] && choose(v[0] as View)} aria-label="Group incidents" className="self-start">
        <ToggleGroupItem value="time" className="px-3">
          By time
        </ToggleGroupItem>
        <ToggleGroupItem value="pattern" className="px-3">
          By pattern
        </ToggleGroupItem>
      </ToggleGroup>
      {view === "time" ? <IncidentList /> : <PatternList />}
    </div>
  )
}

type View = "time" | "pattern"
const VIEW_KEY = "wirewolf.incidents.view"

function readView(): View {
  try {
    return localStorage.getItem(VIEW_KEY) === "pattern" ? "pattern" : "time"
  } catch {
    return "time"
  }
}

/**
 * Incidents folded by pattern, so a problem that keeps coming back reads as one row with a count
 * instead of scattered rows. Pattern, description, and numbers each get their own column.
 */
function PatternList() {
  const all = useLive((s) => s.incidents)
  const meta = useLive((s) => s.meta)
  const now = useNow()
  if (!meta) return <Skeleton className="h-64 w-full rounded-xl" />
  if (all.length === 0) return <p className="py-16 text-center text-muted-foreground">No incidents recorded.</p>
  const groups = groupByPattern(all, now)
  return (
    <Card className="py-2">
      <CardContent className="px-2">
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead className="w-32">Pattern</TableHead>
              <TableHead>What happens</TableHead>
              <TableHead className="text-right">Times</TableHead>
              <TableHead className="text-right">Total</TableHead>
              <TableHead className="hidden sm:table-cell">Last</TableHead>
              <TableHead className="hidden md:table-cell">Whose side</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {groups.map((g) => {
              const info = patternInfo(g.pattern)
              const worst = g.incidents.some((i) => i.severity === "down") ? "down" : "degraded"
              const last = g.incidents[0]
              return (
                <TableRow key={g.pattern} className={cn(!last.ended && "bg-fail/5")}>
                  <TableCell className="align-top">
                    <PatternChip pattern={g.pattern} severity={worst} />
                  </TableCell>
                  <TableCell className="whitespace-normal align-top">
                    <div className="font-medium">{info.what}</div>
                    <div className="mt-0.5 flex flex-wrap gap-x-2 text-[13px] text-muted-foreground">
                      {g.incidents.slice(0, 6).map((i) => (
                        <a key={i.id} href={href({ name: "incident", id: i.id })} onClick={onLinkClick} className="hover:text-foreground hover:underline">
                          <RelTime at={i.started} />
                        </a>
                      ))}
                      {g.incidents.length > 6 && <span>and {g.incidents.length - 6} more</span>}
                    </div>
                  </TableCell>
                  <TableCell className="text-right align-top tabular-nums">{g.incidents.length}</TableCell>
                  <TableCell className="text-right align-top tabular-nums">{duration(new Date(0).toISOString(), new Date(g.total).toISOString())}</TableCell>
                  <TableCell className="hidden align-top sm:table-cell">
                    {last.ended ? <RelTime at={last.started} /> : <span className="text-fail">ongoing</span>}
                  </TableCell>
                  <TableCell className="hidden align-top whitespace-normal text-muted-foreground md:table-cell">
                    {info.sideLabel}
                    {info.side === "unsure" && info.unseen && (
                      <span title={info.unseen} className="cursor-help">
                        {" "}
                        (can't tell)
                      </span>
                    )}
                  </TableCell>
                </TableRow>
              )
            })}
          </TableBody>
        </Table>
      </CardContent>
    </Card>
  )
}

function IncidentList() {
  const all = useLive((s) => s.incidents)
  const meta = useLive((s) => s.meta)
  const now = useNow()
  // Open incidents first, then newest first.
  const incidents = [...all].sort((a, b) => Number(!!a.ended) - Number(!!b.ended) || b.started.localeCompare(a.started))
  if (!meta) return <Skeleton className="h-64 w-full rounded-xl" />
  if (incidents.length === 0) return <p className="py-16 text-center text-muted-foreground">No incidents recorded.</p>
  return (
    <Card className="py-2">
      <CardContent className="px-2">
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Incident</TableHead>
              <TableHead className="hidden md:table-cell">Hop</TableHead>
              <TableHead className="hidden sm:table-cell">Started</TableHead>
              <TableHead className="text-right">Duration</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {incidents.map((i) => (
              <TableRow key={i.id} className={cn(!i.ended && "bg-fail/5")}>
                <TableCell className="whitespace-normal">
                  <a
                    href={href({ name: "incident", id: i.id })}
                    onClick={onLinkClick}
                    className="flex flex-col items-start gap-1 rounded-sm outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring sm:flex-row sm:items-center sm:gap-3"
                  >
                    <SeverityPill severity={i.severity} className="sm:w-24 sm:justify-start" />
                    <span className="font-medium">{i.headline}</span>
                  </a>
                </TableCell>
                <TableCell className="hidden text-muted-foreground md:table-cell">
                  {i.evidence.hops.find((h) => h.id === i.blame)?.label ?? "—"}
                </TableCell>
                <TableCell className="hidden sm:table-cell">
                  <RelTime at={i.started} />
                </TableCell>
                <TableCell className="text-right tabular-nums">
                  {i.ended ? duration(i.started, i.ended) : <span className="text-fail">ongoing · {duration(i.started, null, now)}</span>}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </CardContent>
    </Card>
  )
}

/** An incident from the live list, else fetched. `undefined` while loading, `null` if missing. */
export function useIncident(id: string | undefined): Incident | null | undefined {
  const live = useLive((s) => s.incidents.find((i) => i.id === id))
  const [fetched, setFetched] = useState<Incident | null | undefined>(undefined)
  useEffect(() => {
    if (live || !id) return
    api.incident(id).then(setFetched).catch(() => setFetched(null))
  }, [id, live])
  return live ?? fetched
}

// The chart library loads on demand, so the list of incidents never waits for it.
const IncidentChart = lazy(() => import("@/components/incident-chart"))

export function IncidentView({ id }: { id: string }) {
  const meta = useLive((s) => s.meta)
  const incident = useIncident(id)
  const now = useNow()

  const back = (
    <a href={href({ name: "incidents" })} onClick={onLinkClick} className="inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground">
      <ArrowLeft aria-hidden className="size-4" /> All incidents
    </a>
  )
  if (incident === undefined) return <div className="flex flex-col gap-4">{back}<Skeleton className="h-96 w-full rounded-xl" /></div>
  if (incident === null)
    return (
      <div className="flex flex-col gap-4">
        {back}
        <p className="text-muted-foreground">Incident “{id}” wasn't found.</p>
      </div>
    )

  const blamed = incident.evidence.hops.find((h) => h.id === incident.blame)
  return (
    <div className="flex flex-col gap-5">
      {back}
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <SeverityPill severity={incident.severity} />
            <HelpIcon to={HELP.incident} about="incidents" />
          </div>
          <h1 className="mt-2 text-2xl font-semibold tracking-tight text-balance">{incident.headline}</h1>
          <p className="tabular-nums mt-1 text-sm text-muted-foreground">
            {absolute(incident.started)} → {incident.ended ? absolute(incident.ended) : "ongoing"} ({duration(incident.started, incident.ended, now)})
            {blamed && ` · ${blamed.label}`}
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <CopyReport incident={incident} meta={meta} />
          <AskAi incident={incident.id} />
        </div>
      </div>
      <div>
        <h2 className="mb-2 text-sm font-medium text-muted-foreground">
          Evidence at the worst point · <RelTime at={incident.evidence.at} />
        </h2>
        <SnapshotView
          snapshot={incident.evidence}
          incident={incident.id}
          chart={
            <Suspense fallback={<div className="h-64" />}>
              <IncidentChart incident={incident} />
            </Suspense>
          }
        />
      </div>
    </div>
  )
}

function CopyReport({ incident, meta }: { incident: Incident; meta: Meta | null }) {
  const [copied, setCopied] = useState(false)
  const copy = async () => {
    await copyText(reportText(incident, meta))
    setCopied(true)
    toast.success("Report copied", { description: "Paste it into your ISP's support chat or email." })
    setTimeout(() => setCopied(false), 2000)
  }
  return (
    <Button variant="outline" onClick={copy}>
      {copied ? <Check aria-hidden /> : <ClipboardCopy aria-hidden />}
      {copied ? "Copied" : "Copy report"}
    </Button>
  )
}
