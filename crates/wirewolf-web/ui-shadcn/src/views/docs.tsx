import { useEffect, useState, type MouseEvent } from "react"
import pages from "virtual:docs"
import { Skeleton } from "@/components/ui/skeleton"
import { BASE, href, navigate, onLinkClick } from "@/lib/router"
import "../../docs/docs.css"

/**
 * One page of the documentation. The page arrives as HTML built from the repo's docs/ with the
 * dashboard (docs/render.ts), so it needs no server, no internet, and no sign-in.
 */
export function DocsView({ slug }: { slug: string }) {
  const [doc, setDoc] = useState<{ slug: string; title: string; html: string } | null>(null)
  const load = pages[slug]
  useEffect(() => {
    let current = true
    load?.().then((m) => current && setDoc({ slug, ...m.default }))
    return () => {
      current = false
    }
  }, [slug, load])
  const shown = doc?.slug === slug ? doc : null
  useEffect(() => {
    if (!shown) return
    document.title = `${shown.title} · wirewolf`
    // Reference pages are at the bottom of a list taller than a small window.
    const nav = document.querySelector<HTMLElement>(".docs-nav")
    const here = nav?.querySelector<HTMLElement>("[aria-current]")
    if (nav && here && here.offsetTop + here.offsetHeight > nav.clientHeight) nav.scrollTop = here.offsetTop - nav.clientHeight / 2
    // The browser looked for the heading before the page was here.
    if (location.hash) document.getElementById(decodeURIComponent(location.hash.slice(1)))?.scrollIntoView()
  }, [shown])

  if (!load)
    return (
      <p className="text-muted-foreground">
        There's no page called “{slug}”.{" "}
        <a href={href({ name: "docs" })} onClick={onLinkClick} className="underline underline-offset-4 hover:text-foreground">
          Go to the docs
        </a>
      </p>
    )
  if (!shown) return <Skeleton className="h-96 w-full rounded-xl" />
  // Links between pages stay in the dashboard. Links within the page are the browser's.
  const onClick = (e: MouseEvent) => {
    const a = (e.target as Element).closest("a")
    const to = a?.getAttribute("href")
    if (!a || !to?.startsWith(`${BASE}/docs`) || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return
    e.preventDefault()
    navigate(to)
  }
  return <div key={slug} onClick={onClick} dangerouslySetInnerHTML={{ __html: shown.html }} />
}
