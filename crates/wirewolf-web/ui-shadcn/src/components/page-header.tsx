import type { ReactNode } from "react"
import { Download } from "lucide-react"
import { HelpIcon } from "@/components/help"
import { buttonVariants } from "@/components/ui/button"

/**
 * A page's title and one-line description, in the same style as the Settings header. Now has
 * no header: its verdict headline is the page's h1. `help` is the part of the docs about the page.
 */
export function PageHeader({ title, description, help, children }: { title: string; description: ReactNode; help: string; children?: ReactNode }) {
  return (
    <header className="flex flex-col gap-1 pb-2">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div className="flex items-center gap-2">
          <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
          <HelpIcon to={help} about={title} />
        </div>
        {children}
      </div>
      <p className="text-sm text-muted-foreground">{description}</p>
    </header>
  )
}

/** A link that downloads one of the `/api/v1/export/*.csv` files. */
export function CsvLink({ what, query }: { what: "history" | "incidents" | "speed"; query?: string }) {
  return (
    <a href={`/api/v1/export/${what}.csv${query ? `?${query}` : ""}`} download className={buttonVariants({ variant: "outline", size: "sm" })}>
      <Download aria-hidden />
      Download CSV
    </a>
  )
}
