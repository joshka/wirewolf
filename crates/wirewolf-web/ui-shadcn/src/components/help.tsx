import type { MouseEvent, ReactNode } from "react"
import { CircleHelp } from "lucide-react"
import { cn } from "@/lib/utils"
import { isDesktop, showHelp } from "@/lib/desktop"
import { docsHref } from "@/lib/router"

const style = "rounded-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"

/**
 * Help opens beside the page it explains, never over it: in the desktop app's help window, or in
 * one browser tab that every help link reuses.
 */
const link = (to: string) => ({
  href: docsHref(to),
  target: "wirewolf-help",
  onClick: (e: MouseEvent) => {
    if (!isDesktop) return
    e.preventDefault()
    showHelp(to).catch(console.error)
  },
})

/** A muted text link into the docs (`to` is a `page#heading` from lib/help.ts). */
export function HelpLink({ to, children, className }: { to: string; children: ReactNode; className?: string }) {
  return (
    <a {...link(to)} className={cn(style, "underline underline-offset-4", className)}>
      {children}
    </a>
  )
}

/** A question mark beside a heading, linking to the part of the docs about it. */
export function HelpIcon({ to, about, className }: { to: string; about: string; className?: string }) {
  return (
    <a {...link(to)} aria-label={`Help: ${about}`} title={`Help: ${about}`} className={cn(style, "relative inline-flex shrink-0 after:absolute after:-inset-2.5 print:hidden", className)}>
      <CircleHelp aria-hidden className="size-4" />
    </a>
  )
}
