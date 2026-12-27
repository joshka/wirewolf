// Turns the Markdown in the repo's docs/ into complete pages (navigation, article, contents) when
// the dashboard or the website is built. Both show the same HTML, styled by docs.css; only the
// links differ. A link to a page or heading that doesn't exist fails the build.

import { existsSync, readFileSync } from "node:fs"
import path from "node:path"
import type { HLJSApi } from "highlight.js"
import hljs from "highlight.js/lib/core"
import bash from "highlight.js/lib/languages/bash"
import ini from "highlight.js/lib/languages/ini"
import yaml from "highlight.js/lib/languages/yaml"
import { Marked, type Tokens } from "marked"
import { PAGES, SECTIONS, type Page } from "./pages.ts"

export const DOCS_DIR = path.resolve(import.meta.dirname, "../../../../docs")
const REPO = "https://github.com/joshka/wirewolf/blob/main"

export interface Doc {
  slug: string
  /** The page's own heading, as plain text. */
  title: string
  /** Its first paragraph, as plain text. */
  description: string
  /** Ids of its headings, which links can point at. */
  ids: string[]
  html: string
}

interface Heading {
  depth: number
  id: string
  html: string
}

interface Parsed {
  page: Page
  title: string
  description: string
  headings: Heading[]
  body: string
}

const escape = (s: string) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;")
const text = (html: string) =>
  html
    .replace(/<[^>]+>/g, "")
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&#39;", "'")
    .replaceAll("&amp;", "&")

/** The id GitHub gives a heading, so the same links work there. */
export const headingId = (title: string) =>
  title
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, "")
    .trim()
    .replace(/\s/g, "-")

// `ini` covers TOML too.
hljs.registerLanguage("ini", ini)
// The stock grammar leaves most commands plain, so mark the command on each line, and its flags.
hljs.registerLanguage("bash", (api: HLJSApi) => {
  const grammar = bash(api)
  grammar.contains.unshift({ scope: "title", begin: /^[\w./-]+(?=\s|$)/m }, { scope: "attr", begin: /(?<=\s)--?[a-zA-Z][\w-]*/ })
  return grammar
})
hljs.registerLanguage("yaml", yaml)
const LANGUAGES: Record<string, string | undefined> = { sh: "bash", toml: "ini", ini: "ini", yaml: "yaml" }

/** Code with its syntax marked up in `hljs-` classes, which docs.css colours. */
function code({ text: source, lang = "" }: Tokens.Code): string {
  const language = LANGUAGES[lang]
  if (!language && lang && lang !== "text") throw new Error(`no highlighting for \`${lang}\` code: add it to LANGUAGES`)
  const body = language
    ? hljs
        .highlight(source, { language })
        // The ini grammar finds the "on" in network-online.target.
        .value.replace(/(?<=[\w-])<span class="hljs-literal">(\w+)<\/span>|<span class="hljs-literal">(\w+)<\/span>(?=[\w-])/g, "$1$2")
    : escape(source)
  // Focusable, because a long line makes it scroll.
  return `<pre tabindex="0"><code>${body}</code></pre>\n`
}

function parse(page: Page, hrefFor: (href: string, from: Page) => string): Parsed {
  const headings: Heading[] = []
  let title = ""
  let description = ""
  const marked = new Marked({
    renderer: {
      code,
      // Long paths may break after a separator, rather than in the middle of a word.
      codespan: ({ text: source }) => `<code>${escape(source).replace(/[/?]|&amp;/g, "$&<wbr>")}</code>`,
      heading({ tokens, depth }) {
        const html = this.parser.parseInline(tokens)
        if (depth === 1) {
          title = text(html)
          return `<h1>${html}</h1>\n`
        }
        const id = headingId(text(html))
        if (headings.some((h) => h.id === id)) throw new Error(`docs/${page.file} has two headings called "${text(html)}"`)
        headings.push({ depth, id, html })
        return `<h${depth} id="${id}">${html}<a class="docs-anchor" href="#${id}" aria-label="Link to this section">#</a></h${depth}>\n`
      },
      paragraph({ tokens }) {
        const html = this.parser.parseInline(tokens)
        description ||= text(html).replace(/\s+/g, " ")
        return `<p>${html}</p>\n`
      },
      link({ href, tokens }) {
        const to = hrefFor(href, page)
        const external = /^https?:/.test(to) ? ' target="_blank" rel="noreferrer"' : ""
        return `<a href="${escape(to)}"${external}>${this.parser.parseInline(tokens)}</a>`
      },
      // Comments are notes to whoever edits the file.
      html: ({ text: raw }) => (raw.trimStart().startsWith("<!--") ? "" : raw),
    },
  })
  const body = (marked.parse(readFileSync(path.join(DOCS_DIR, page.file), "utf8")) as string).replaceAll("<table>", '<div class="docs-table" tabindex="0"><table>').replaceAll("</table>", "</table></div>")
  if (!title) throw new Error(`docs/${page.file} has no title`)
  return { page, title, description, headings, body }
}

/** Every page. `link` gives the address of a page from its slug. */
export function renderDocs(link: (slug: string) => string): Doc[] {
  const links: { from: Page; to: Page; id: string }[] = []
  const hrefFor = (href: string, from: Page) => {
    if (/^[a-z]+:/.test(href)) return href
    const [file, id = ""] = href.split("#")
    const to = file ? PAGES.find((p) => p.file === file) : from
    if (to) {
      links.push({ from, to, id })
      return (file ? link(to.slug) : "") + (id && `#${id}`)
    }
    if (!existsSync(path.join(DOCS_DIR, file))) throw new Error(`docs/${from.file} links to ${href}, which doesn't exist`)
    return `${REPO}/${path.posix.join("docs", file)}${id && `#${id}`}`
  }
  const parsed = PAGES.map((page) => parse(page, hrefFor))
  for (const { from, to, id } of links) {
    const target = parsed.find((p) => p.page === to)!
    if (id && !target.headings.some((h) => h.id === id)) throw new Error(`docs/${from.file} links to ${to.file}#${id}, but there's no such heading`)
  }
  return parsed.map((doc, i) => ({
    slug: doc.page.slug,
    title: doc.title,
    description: doc.description,
    ids: doc.headings.map((h) => h.id),
    html: layout(doc, PAGES[i - 1], PAGES[i + 1], link),
  }))
}

function layout(doc: Parsed, previous: Page | undefined, next: Page | undefined, link: (slug: string) => string): string {
  const contents = doc.headings.filter((h) => h.depth === 2)
  const toc = contents.map((h) => `<li><a href="#${h.id}">${h.html}</a></li>`).join("")
  const nav = SECTIONS.map(
    (s) =>
      `<h2>${s.title}</h2><ul>${s.pages
        .map((p) => {
          const here = p === doc.page
          return `<li><a href="${link(p.slug)}"${here ? ' aria-current="page"' : ""}>${p.label}</a>${here && toc ? `<ul class="docs-inline-toc">${toc}</ul>` : ""}</li>`
        })
        .join("")}</ul>`,
  ).join("")
  const step = (p: Page | undefined, rel: string, label: string) => (p ? `<a href="${link(p.slug)}" rel="${rel}"><small>${label}</small>${p.label}</a>` : "<span></span>")
  // Narrow screens get the same navigation, folded away above the article.
  return `<div class="docs">
<nav class="docs-nav" aria-label="Documentation">${nav}</nav>
<details class="docs-menu"><summary><span>Docs</span> ${doc.page.label}</summary><nav aria-label="Documentation">${nav}</nav></details>
<article class="docs-article">
${doc.body}<nav class="docs-steps" aria-label="Previous and next page">${step(previous, "prev", "Previous")}${step(next, "next", "Next")}</nav>
</article>
${toc ? `<nav class="docs-toc" aria-labelledby="docs-toc"><h2 id="docs-toc">On this page</h2><ul>${toc}</ul></nav>` : "<div></div>"}
</div>`
}
