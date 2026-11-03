import type { Sample } from "./api"

export type Point = { t: number } & Record<string, number | null>

/** How a bucket's round trips are summarised. Loss is always the worst in the bucket. */
export type Agg = "avg" | "p95" | "max"

const SEC = 1e3
const MIN = 60 * SEC
/** Bucket sizes a reader can name: "avg · 2 min". */
const STEPS = [5 * SEC, 10 * SEC, 30 * SEC, MIN, 2 * MIN, 5 * MIN, 10 * MIN, 15 * MIN, 30 * MIN, 60 * MIN, 2 * 60 * MIN, 3 * 60 * MIN, 6 * 60 * MIN, 12 * 60 * MIN, 24 * 60 * MIN]

const percentile = (sorted: number[], p: number) => sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))]

/**
 * The gap between one hop's samples, so buckets can't be smaller than the sampling. A window
 * can mix coarse history with fine live samples, so it's the gap most samples fall under (the
 * 90th percentile), not the median, or the coarse part would render as dots.
 */
function sampleInterval(samples: Sample[]): number {
  const byHop = new Map<string, number[]>()
  for (const s of samples) {
    const list = byHop.get(s.hop) ?? []
    list.push(new Date(s.at).getTime())
    byHop.set(s.hop, list)
  }
  let busiest: number[] = []
  for (const list of byHop.values()) if (list.length > busiest.length) busiest = list
  if (busiest.length < 3) return 0
  const deltas = busiest.slice(1).map((t, i) => t - busiest[i]).sort((a, b) => a - b)
  return percentile(deltas, 0.9)
}

/** The longest span any hourly (or longer) summary in `samples` covers, in ms. */
const summarySpan = (samples: Sample[]) => samples.reduce((m, s) => Math.max(m, (s.span_s ?? 0) * SEC), 0)

/**
 * The bucket size for a window: a named step no smaller than the sampling or `span / points`.
 * Summaries are already one per span, so a bucket only needs to be as wide as that.
 */
export function bucketStep(samples: Sample[], from: number, to: number, points = 300): number {
  const span = summarySpan(samples)
  const want = Math.max((to - from) / points, span || 1.5 * sampleInterval(samples))
  return STEPS.find((s) => s >= want) ?? STEPS[STEPS.length - 1]
}

/**
 * A burst's spread, per bucket: the fastest ping, the worst p95 and slowest ping (spikes are
 * the point), the mean of the inner percentiles, and the probes sent in total.
 */
const SPREAD = [
  ["min", "rtt_min_ms", (v: number[]) => Math.min(...v)],
  ["p10", "rtt_p10_ms", (v: number[]) => v.reduce((a, b) => a + b, 0) / v.length],
  ["p25", "rtt_p25_ms", (v: number[]) => v.reduce((a, b) => a + b, 0) / v.length],
  ["p75", "rtt_p75_ms", (v: number[]) => v.reduce((a, b) => a + b, 0) / v.length],
  ["p90", "rtt_p90_ms", (v: number[]) => v.reduce((a, b) => a + b, 0) / v.length],
  ["p95", "rtt_p95_ms", (v: number[]) => Math.max(...v)],
  ["max", "rtt_max_ms", (v: number[]) => Math.max(...v)],
  ["sent", "sent", (v: number[]) => v.reduce((a, b) => a + b, 0)],
] as const

const summarise = (v: number[], agg: Agg): number => {
  if (agg === "avg") return v.reduce((a, b) => a + b, 0) / v.length
  const sorted = v.slice().sort((a, b) => a - b)
  return agg === "max" ? sorted[sorted.length - 1] : percentile(sorted, 0.95)
}

/** An empty stretch longer than this many buckets is a real silence, not a coarser sampling. */
const GAP_BUCKETS = 3

/**
 * Samples bucketed into fixed slots of `step` across the window. Every slot is present. A hop
 * with no sample in a slot gets a value interpolated from its neighbours when they are close
 * (history can be sampled more coarsely than the buckets), and `null` when the silence is
 * longer than a few buckets, so the line breaks where a hop stopped answering rather than
 * drawing through an outage. Keys are `<hop>_rtt` and `<hop>_loss`, and for hops whose samples
 * carry a burst spread, `<hop>_min`, `_p10`, `_p25`, `_p75`, `_p90`, `_p95`, `_max`, and `_sent`.
 */
export function bucket(samples: Sample[], from: number, to: number, { points = 300, agg = "avg" as Agg, step = 0 } = {}): { data: Point[]; step: number } {
  step ||= bucketStep(samples, from, to, points)
  const start = Math.floor(from / step) * step
  const slots = new Map<number, { rtt: Record<string, number[]>; loss: Record<string, number>; spread: Record<string, number[]> }>()
  const hops = new Set<string>()
  const spreadKeys = new Set<string>()
  for (const s of samples) {
    const t = new Date(s.at).getTime()
    if (t < from || t > to) continue
    hops.add(s.hop)
    const k = start + Math.floor((t - start) / step) * step
    let slot = slots.get(k)
    if (!slot) slots.set(k, (slot = { rtt: {}, loss: {}, spread: {} }))
    const rtt = rttFor(s, agg)
    if (rtt != null) (slot.rtt[s.hop] ??= []).push(rtt)
    for (const [name, field] of SPREAD) {
      const v = s[field]
      if (v == null) continue
      const key = `${s.hop}_${name}`
      spreadKeys.add(key)
      ;(slot.spread[key] ??= []).push(v)
    }
    if (s.loss_pct != null) slot.loss[s.hop] = Math.max(slot.loss[s.hop] ?? 0, s.loss_pct)
  }
  const data: Point[] = []
  for (let t = start; t <= to; t += step) {
    const p: Point = { t }
    const slot = slots.get(t)
    for (const hop of hops) {
      p[`${hop}_rtt`] = slot?.rtt[hop] ? summarise(slot.rtt[hop], agg) : null
      p[`${hop}_loss`] = slot?.loss[hop] ?? null
    }
    for (const [name, , combine] of SPREAD) {
      for (const hop of hops) {
        const key = `${hop}_${name}`
        if (!spreadKeys.has(key)) continue
        const v = slot?.spread[key]
        p[key] = v ? combine(v) : null
      }
    }
    data.push(p)
  }
  for (const hop of hops) {
    fillShortGaps(data, `${hop}_rtt`, (a, b, f) => a + (b - a) * f)
    fillShortGaps(data, `${hop}_loss`, (a, b) => Math.max(a, b))
  }
  for (const key of spreadKeys) fillShortGaps(data, key, (a, b, f) => a + (b - a) * f)
  return { data, step }
}

/**
 * The round trip a sample adds to a bucket. A summary (`span_s`) brings the figure it already
 * worked out from every sample in its hour: its p95 for p95, its slowest probe for max.
 */
function rttFor(s: Sample, agg: Agg): number | null {
  if (!s.span_s) return s.rtt_ms
  if (agg === "p95") return s.rtt_p95_ms ?? s.rtt_ms
  if (agg === "max") return s.rtt_max_ms ?? s.rtt_ms
  return s.rtt_ms
}

/** Fills runs of nulls shorter than GAP_BUCKETS from the values either side; longer runs stay null. */
function fillShortGaps(data: Point[], key: string, mix: (a: number, b: number, f: number) => number) {
  let prev = -1
  for (let i = 0; i < data.length; i++) {
    if (data[i][key] == null) continue
    if (prev >= 0 && i - prev > 1 && i - prev <= GAP_BUCKETS) {
      const a = data[prev][key]!
      const b = data[i][key]!
      for (let k = prev + 1; k < i; k++) data[k][key] = mix(a, b, (k - prev) / (i - prev))
    }
    prev = i
  }
}

/** Last, mean, p95, worst round trip and worst loss for one hop's samples in a window. */
export interface SeriesStats {
  last: number | null
  avg: number | null
  p95: number | null
  max: number | null
  loss: number | null
  samples: number
}

export function stats(samples: Sample[], hop: string): SeriesStats {
  const mine = samples.filter((s) => s.hop === hop)
  const rtt = mine.map((s) => s.rtt_ms).filter((v): v is number => v != null)
  const sorted = mine.map((s) => rttFor(s, "p95")).filter((v): v is number => v != null).sort((a, b) => a - b)
  const worst = mine.map((s) => rttFor(s, "max")).filter((v): v is number => v != null)
  const losses = mine.map((s) => s.loss_pct).filter((v): v is number => v != null)
  return {
    last: rtt.length ? rtt[rtt.length - 1] : null,
    avg: rtt.length ? rtt.reduce((a, b) => a + b, 0) / rtt.length : null,
    p95: rtt.length ? percentile(sorted, 0.95) : null,
    max: worst.length ? Math.max(...worst) : null,
    loss: losses.length ? losses.reduce((a, b) => a + b, 0) / losses.length : null,
    samples: mine.length,
  }
}

/** "2 min", "30 s", "1 h": a bucket size as people say it. */
export function stepLabel(step: number): string {
  if (step < MIN) return `${Math.round(step / SEC)} s`
  if (step < 60 * MIN) return `${Math.round(step / MIN)} min`
  return `${Math.round(step / (60 * MIN))} h`
}


