import type { Plugin } from "vite"
import { DOCS_DIR, renderDocs, type Doc } from "./render.ts"

const PREFIX = "virtual:docs"

/**
 * Serves the documentation to the dashboard, already rendered: `virtual:docs` maps each slug to a
 * function that loads its page, so a page is fetched only when it's opened.
 */
export function docs(): Plugin {
  let base = "/"
  let pages: Doc[] | null = null
  const all = () => (pages ??= renderDocs((slug) => `${base}docs${slug && `/${slug}`}`))
  return {
    name: "wirewolf-docs",
    configResolved(config) {
      base = config.base
    },
    resolveId: (id) => (id === PREFIX || id.startsWith(`${PREFIX}/`) ? `\0${id}` : undefined),
    load(id) {
      if (id === `\0${PREFIX}`) return `export default {${all().map((d) => `${JSON.stringify(d.slug)}: () => import("${PREFIX}/${d.slug || "index"}")`)}}`
      if (!id.startsWith(`\0${PREFIX}/`)) return
      const name = id.slice(PREFIX.length + 2)
      const { title, html } = all().find((d) => (d.slug || "index") === name)!
      return `export default ${JSON.stringify({ title, html })}`
    },
    // In dev, an edited page shows up without a restart.
    configureServer(server) {
      server.watcher.add(DOCS_DIR)
      server.watcher.on("change", (file) => {
        if (!file.startsWith(DOCS_DIR)) return
        pages = null
        for (const m of server.moduleGraph.idToModuleMap.values()) if (m.id?.startsWith(`\0${PREFIX}`)) server.moduleGraph.invalidateModule(m)
        server.ws.send({ type: "full-reload" })
      })
    },
  }
}
