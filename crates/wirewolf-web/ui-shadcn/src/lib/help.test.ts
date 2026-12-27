import { describe, expect, it } from "vitest"
import { renderDocs } from "../../docs/render"
import { HELP, VERDICT_HELP, verdictHelp } from "./help"

// Rendering also checks every link between the docs pages.
const docs = renderDocs((slug) => `/docs/${slug}`)

describe("help links", () => {
  it.each(Object.entries({ ...HELP, ...VERDICT_HELP }))("%s points at a heading that exists", (_, to) => {
    const [slug, id] = to.split("#")
    const page = docs.find((d) => d.slug === slug)
    expect(page, slug).toBeDefined()
    if (id) expect(page!.ids).toContain(id)
  })

  it("explains a verdict by its cause", () => {
    const v = { severity: "down", headline: "", blame: "dns", pattern: "dns_only" } as const
    expect(verdictHelp(v)).toBe("verdicts#dns-is-failing")
    expect(verdictHelp({ ...v, severity: "degraded" })).toBe("verdicts#name-lookups-are-slow")
    expect(verdictHelp({ ...v, severity: "degraded", blame: "internet", pattern: "ipv6_broken" })).toBe("verdicts#only-ipv6-or-ipv4-is-broken")
    expect(verdictHelp({ ...v, blame: "target:nas" })).toBe("verdicts#a-target-is-failing")
    expect(verdictHelp({ ...v, severity: "healthy", blame: null })).toBeNull()
  })
})

describe("docs", () => {
  it("links between pages at the address it's given, and to GitHub for pages that aren't here", () => {
    const start = docs.find((d) => d.slug === "")!
    expect(start.html).toContain('href="/docs/verdicts"')
    expect(docs.find((d) => d.slug === "mac-app")!.html).toContain("https://github.com/joshka/wirewolf/blob/main/docs/releasing-the-app.md#building")
  })

  it("leaves out comments for editors", () => {
    expect(docs.some((d) => d.html.includes("<!--"))).toBe(false)
  })
})
