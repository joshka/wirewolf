// wirewolf's charts: the generic time-series chart with hops, incidents, and speed tests fed in.

import { ReferenceLine } from "recharts"
import { ChartLegend, ChartLegendContent } from "@/components/ui/chart"
import type { HopKind, Incident, SpeedRun } from "@/lib/api"
import { bucket, stepLabel, type Agg, type Point } from "@/lib/bucket"
import { pct } from "@/lib/format"
import { hopColor } from "@/lib/colors"
import { useLive } from "@/lib/live"
import { zoneLabel } from "@/lib/ticks"
import { ChartNote, TimeSeriesChart, unitValue, type Band, type Scale, type Series, type SmokeLayer } from "./time-series"

export { bucket, hopColor, stepLabel, ChartNote }
export type { Agg, Scale }

export interface HopSeries {
  id: string
  kind: HopKind
  label: string
}

/** Round trips above this are slow enough to count against the connection. */
export const SLOW_RTT_MS = 100

/** Incidents as shaded bands, clipped to the window. */
export function incidentBands(incidents: Incident[], from: number, to: number): Band[] {
  return incidents
    .map((inc) => ({ from: new Date(inc.started).getTime(), to: inc.ended ? new Date(inc.ended).getTime() : Date.now(), tone: inc.severity === "down" ? ("fail" as const) : ("warn" as const) }))
    .filter((b) => b.to >= from && b.from <= to)
}

/**
 * RTT or loss over time for several hops, with incidents shaded. `focus` picks one hop out and
 * fades the rest; `blame` makes a hop bold without fading the others.
 */
export function TimeChart({
  data,
  hops,
  metric,
  from,
  to,
  step,
  aggregation = "avg",
  scale = metric === "rtt" ? "log" : "linear",
  incidents = [],
  focus = null,
  blame = null,
  threshold = metric === "rtt",
  endLabels = true,
  gutter,
  syncId,
  onSelect,
  spread = false,
  className = "aspect-auto h-64 w-full",
  label,
}: {
  data: Point[]
  hops: HopSeries[]
  metric: "rtt" | "loss"
  from: number
  to: number
  step?: number
  aggregation?: Agg
  scale?: Scale
  incidents?: Incident[]
  /** A hop id to highlight; the other lines fade so it can be followed through the overlap. */
  focus?: string | null
  /** The hop blamed for the current state: drawn bold. */
  blame?: string | null
  threshold?: boolean
  endLabels?: boolean
  gutter?: number
  syncId?: string
  onSelect?: (from: number, to: number) => void
  /** Shade each hop's burst spread behind its RTT line and colour the line where it lost packets. */
  spread?: boolean
  className?: string
  label?: string
}) {
  // Loss is zero almost always, and lines at zero hide each other, so only hops that lost
  // packets in this window are drawn (all of them if none did).
  const lossy = metric === "loss" ? hops.filter((h) => data.some((p) => (p[`${h.id}_loss`] ?? 0) > 0)) : hops
  const drawn = lossy.length > 0 ? lossy : hops
  const series: Series[] = drawn.map((h) => ({
    key: `${h.id}_${metric}`,
    label: h.label,
    color: hopColor[h.kind],
    weight: focus ? (focus === h.id ? "bold" : "faded") : blame === h.id ? "bold" : "normal",
  }))
  const unit = metric === "rtt" ? "ms" : "%"
  // Loss tops out at the first of 5, 10, 25, 50 or 100% above the worst bucket, with three round ticks.
  const worstLoss = Math.max(0, ...data.flatMap((p) => drawn.map((h) => p[`${h.id}_loss`] ?? 0)))
  const lossTop = [5, 10, 25, 50, 100].find((v) => v >= worstLoss) ?? 100
  const smoked = spread && metric === "rtt" ? drawn : []
  const smoke = smoked.flatMap((h) => smokeLayers(data, h.id, hopColor[h.kind]))
  // Only one line can be tinted; spread charts are for one hop.
  const tinted = smoke.length > 0 && smoked.length === 1 ? smoked[0].id : null
  return (
    <TimeSeriesChart
      data={data}
      series={series}
      from={from}
      to={to}
      unit={unit}
      scale={metric === "rtt" ? scale : "linear"}
      step={step}
      aggregation={metric === "rtt" ? aggregation : "max"}
      bands={incidentBands(incidents, from, to)}
      threshold={threshold && metric === "rtt" ? { value: SLOW_RTT_MS, label: `${SLOW_RTT_MS} ms limit` } : undefined}
      curve={metric === "loss" ? "stepAfter" : "monotone"}
      yDomain={metric === "loss" ? [0, lossTop] : undefined}
      yTicks={metric === "loss" ? [0, lossTop / 2, lossTop] : undefined}
      endLabels={endLabels}
      gutter={gutter}
      syncId={syncId}
      onSelect={onSelect}
      extra={metric === "rtt" ? (smoke.length > 0 ? spreadNote : lossNote) : undefined}
      smoke={smoke}
      tint={tinted ? { key: `${tinted}_rtt`, color: (p) => lossTone(p[`${tinted}_loss`]) } : undefined}
      className={className}
      label={label ?? `${metric === "rtt" ? "Round-trip time" : "Packet loss"} of ${drawn.map((h) => h.label).join(", ")}`}
    />
  )
}

/**
 * A hop's burst spread as smoke: min to p95 by default, or with `probe.spread = "graded"`,
 * min to max, p10 to p90, and p25 to p75, darker where more pings landed.
 */
export function smokeLayers(data: Point[], hop: string, color: string): SmokeLayer[] {
  const has = (k: string) => data.some((p) => p[`${hop}_${k}`] != null)
  const layer = (lo: string, hi: string, opacity: number) => ({ lo: `${hop}_${lo}`, hi: `${hop}_${hi}`, color, opacity })
  if (has("p25") && has("p75")) return [layer("min", "max", 0.1), layer("p10", "p90", 0.16), layer("p25", "p75", 0.26)]
  if (has("min") && has("p95")) return [layer("min", "p95", 0.2)]
  return []
}

/** The median's colour where the hop lost packets: amber under 10%, red from 10%. */
const lossTone = (loss: number | null | undefined) => (loss == null || loss <= 0 ? null : loss < 10 ? "var(--warn)" : "var(--fail)")

/** On a spread chart's tooltip: the loss, then the spread under the median. */
const spreadNote = (point: Point, s: Series) => {
  const hop = s.key.replace(/_rtt$/, "")
  const [min, p95, max, sent] = ["min", "p95", "max", "sent"].map((k) => point[`${hop}_${k}`])
  return (
    <>
      {lossNote(point, s)}
      {min != null && p95 != null && (
        <span className="block text-right font-normal text-muted-foreground">
          {unitValue.ms(min)} – {unitValue.ms(p95)} p95{max != null && ` · max ${unitValue.ms(max)}`}
          {sent != null && ` · ${Math.round(sent)} sent`}
        </span>
      )}
    </>
  )
}

/** On the RTT tooltip, a hop that lost packets in the bucket says so. */
const lossNote = (point: Point, s: Series) => {
  const loss = point[s.key.replace(/_rtt$/, "_loss")]
  return loss != null && loss > 0 ? <span className="text-fail"> · {pct(loss)} loss</span> : null
}

/** "avg · 2 min · log · AEDT": how to read a chart, for its footer. */
export function readingNote({ step, aggregation = "avg", scale }: { step?: number; aggregation?: Agg; scale?: Scale }): string[] {
  return [step ? `${aggregation} · ${stepLabel(step)}` : aggregation, scale === "log" ? "log scale" : scale === "linear" ? "linear" : "", zoneLabel()].filter(Boolean)
}

const speedSeries: Series[] = [
  { key: "down", label: "Download", color: "var(--chart-1)" },
  { key: "up", label: "Upload", color: "var(--chart-2)" },
]

/** Download and upload per completed speed test. Without `from`/`to` it spans the data. */
export function SpeedChart({
  runs,
  from,
  to,
  incidents = [],
  syncId,
  gutter,
  className = "aspect-auto h-56 w-full",
}: {
  runs: SpeedRun[]
  from?: number
  to?: number
  incidents?: Incident[]
  syncId?: string
  gutter?: number
  className?: string
}) {
  const plan = useLive((s) => s.plan)
  const data: Point[] = runs
    .filter((r) => r.state === "complete")
    .map((r) => ({ t: new Date(r.started).getTime(), down: r.down_mbps, up: r.up_mbps }))
    .filter((p) => (from == null || p.t >= from) && (to == null || p.t <= to))
    .sort((a, b) => a.t - b.t)
  if (data.length === 0) return <p className="py-10 text-center text-sm text-muted-foreground">No completed speed tests in this range.</p>
  const lo = from ?? data[0].t
  const hi = to ?? data[data.length - 1].t
  // Three round ticks, the same on every speed chart, so small and large charts read alike.
  const peak = Math.max(...data.flatMap((p) => [p.down ?? 0, p.up ?? 0]), plan.down ?? 0, plan.up ?? 0)
  const tick = peak > 2000 ? 1000 : peak > 400 ? 250 : peak > 80 ? 50 : 10
  const top = Math.max(tick, Math.ceil(peak / tick / 2) * tick * 2)
  return (
    <TimeSeriesChart
      data={data}
      series={speedSeries}
      from={lo}
      to={hi}
      unit="Mbps"
      yDomain={[0, top]}
      yTicks={[0, top / 2, top]}
      bands={incidentBands(incidents, lo, hi)}
      // Tests are separate measurements, so straight segments: a curve invents values between them.
      curve="linear"
      dots
      endLabels={false}
      gutter={gutter}
      syncId={syncId}
      className={className}
      label="Download and upload speed per test"
    >
      {/* The speeds paid for, dashed in each direction's colour. */}
      {speedSeries.map((s) => {
        const v = plan[s.key as "down" | "up"]
        return v != null ? <ReferenceLine key={s.key} y={v} stroke={s.color} strokeDasharray="4 4" strokeOpacity={0.6} ifOverflow="extendDomain" /> : null
      })}
      <ChartLegend content={<ChartLegendContent />} />
    </TimeSeriesChart>
  )
}
