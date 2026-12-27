# Website

The website is a home page, the user documentation at `/docs/`, and the dashboard running on scripted
data at `/demo/`, so people can try wirewolf without installing it. It is static files: no server runs, and the demo stays in the
visitor's browser. Cloudflare adds its [Web Analytics](https://developers.cloudflare.com/web-analytics/)
script to count visits.

## How the demo runs without a server

`wirewolf serve --demo` publishes scripted data into the same hub that the live probes use.
`crates/wirewolf-demo` compiles that hub, the demo script, and the diagnosis to WebAssembly.
`site/demo/boot.js` loads it before the dashboard and answers the dashboard's own requests
(`fetch`, the event stream, CSV links) from it. The dashboard is the same code the server embeds,
built with `/demo/` as its base path.

A link can choose the scene: `/demo/?scenario=dns_down`. The ids are those of
`wirewolf serve --demo --scenario`.

`site/demo/api.js` maps each request to the demo. When the dashboard starts using a new endpoint,
add it there, with a method in `crates/wirewolf-demo` if it needs one.

## The documentation

`/docs/` has the same pages as the dashboard's **Docs**, from the same Markdown and renderer (see
[Documentation and help links](ui.md#documentation-and-help-links)). Here each one is a plain HTML file
that needs no script, so it loads quickly and search engines can read it. `site/src/docs.html` is the
frame around them. Deploy the site after each release, so it describes the version people install.

## Building

Needs Rust with the WebAssembly target, Node, and pnpm:

```sh
rustup target add wasm32-unknown-unknown
cd site
node build.mjs       # writes site/dist
npm test             # checks the built demo's API
node preview.mjs     # http://127.0.0.1:7466
```

The build installs the matching `wasm-bindgen` into `target/tools` if it isn't on your `PATH`,
which takes a couple of minutes once. Install `wasm-opt`
([Binaryen](https://github.com/WebAssembly/binaryen)) before a deploy: it halves the demo's size.

The home page's verdicts, chart, and incidents come from the demo at build time
(`site/src/index.html` is the template), so they always match what the demo shows.

`site/public/og.png` is the picture shown when someone shares a link. It goes through Git LFS, so
run `git lfs pull` before a deploy.

## Deploying

The site is an assets-only [Cloudflare Worker](https://developers.cloudflare.com/workers/static-assets/),
configured by `site/cloudflare.config.ts`. With the
[`cf` CLI](https://developers.cloudflare.com/cf/) signed in:

```sh
cd site
node build.mjs
cf deploy ./dist --dry-run
cf deploy ./dist
```

The build writes `_headers` (including the content security policy) and `_redirects` (so a reload
of a dashboard page finds the dashboard). To move to another address, change `domains` in
`cloudflare.config.ts` and `ORIGIN` in `build.mjs`.
