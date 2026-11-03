import { Check, X } from "lucide-react"
import { cn } from "@/lib/utils"
import type { Pattern, Severity } from "@/lib/api"
import { patternInfo, type WorksGrid } from "@/lib/patterns"

const tone: Record<Severity, string> = {
  down: "text-fail border-fail/40",
  degraded: "text-warn border-warn/40",
  healthy: "text-muted-foreground border-border",
  unknown: "text-muted-foreground border-border",
}

/** The pattern's short name in an outlined pill, coloured by severity when there is one. */
export function PatternChip({ pattern, severity, className }: { pattern: Pattern | null | undefined; severity?: Severity; className?: string }) {
  return (
    <span
      className={cn(
        "inline-flex items-center rounded-full border px-2 text-[11.5px] leading-5 font-semibold whitespace-nowrap",
        tone[severity ?? "unknown"],
        className,
      )}
    >
      {patternInfo(pattern).label}
    </span>
  )
}

/** What works and what doesn't, one row per address family or resolver. */
export function WorksTable({ grid, className }: { grid: WorksGrid; className?: string }) {
  return (
    <div className={cn("max-w-[68ch] overflow-hidden rounded-md border text-[13px]", className)}>
      <table className="w-full table-fixed tabular-nums">
        <thead className="bg-muted/50 text-left text-muted-foreground">
          <tr>
            <th className="w-[38%] px-3 py-1.5 font-medium" />
            {grid.columns.map((c) => (
              <th key={c} className="px-3 py-1.5 font-medium">
                {c}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {grid.rows.map((r) => (
            <tr key={r.label} className="border-t">
              <td className="truncate px-3 py-1.5 text-muted-foreground">{r.label}</td>
              {r.cells.map((c, i) => (
                <td key={i} className={cn("px-3 py-1.5", c.ok ? "text-pass" : "text-fail")}>
                  <span className="inline-flex items-center gap-1">
                    {c.ok ? <Check aria-hidden className="size-3.5" /> : <X aria-hidden className="size-3.5" />}
                    <span className="sr-only">{c.ok ? "works:" : "fails:"}</span>
                    {c.text}
                  </span>
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}
