// The website as an assets-only Worker: `cf deploy ./dist` uploads what `node build.mjs` made.
// No server code runs. See docs/website.md.
export default {
  worker: {
    name: "wirewolf-site",
    compatibilityDate: "2026-12-01",
    domains: ["wirewolf.joshka.net"],
  },
}
