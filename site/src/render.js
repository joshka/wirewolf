// Turns demo data into HTML. The build uses it to fill in the page, so it reads without
// JavaScript, and the page uses it again when a visitor picks another fault.

const escapes = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }
export const esc = (s) => String(s).replace(/[&<>"]/g, (c) => escapes[c])

const mark = { pass: "✓", warn: "!", fail: "×", skip: "" }
const word = { pass: "OK", warn: "Degraded", fail: "Failing", skip: "Skipped" }
const tone = { healthy: "pass", degraded: "warn", down: "fail" }

export const path = (scene) =>
  scene.hops
    .map(
      (h) => `<li class="${h.status}${h.id === scene.blame ? " blamed" : ""}"><i aria-hidden="true">${mark[h.status]}</i>
<b>${esc(h.label)}</b><span class="sr">${word[h.status]}:</span> <small>${h.status === "skip" ? "Not tested, it’s past the break" : esc(h.summary)}</small></li>`,
    )
    .join("")

export const verdict = (scene) =>
  `<div><h2 class="t-${tone[scene.severity]}">${esc(scene.headline)}</h2><p>${esc(scene.bottom_line)}</p></div>` +
  (scene.fix_hint ? `<div><h3>Try this first</h3><p class="muted">${esc(scene.fix_hint)}</p></div>` : "")

const what = {
  ipv6_broken: "IPv6 stopped working",
  wifi_local: "The Wi-Fi dropped packets",
  isp_down: "The internet provider went down",
}
const where = { gateway: "Gateway", isp: "ISP", internet: "Internet", dns: "DNS" }

/** Times depend on the visitor's clock, so the page fills them in. */
export const incidents = (list) =>
  list
    .toReversed()
    .map(
      (i) => `<li><a href="/demo/incidents/${i.id}"><time data-minute="${i.minute}"></time><b>${what[i.pattern] ?? "DNS stopped answering"}</b>
<span>${i.minutes} minutes</span><span class="t-${i.severity === "down" ? "fail" : "warn"}">${where[i.blame]}</span></a></li>`,
    )
    .join("")
