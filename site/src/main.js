import { path, verdict } from "./render.js"

const data = JSON.parse(document.getElementById("data").textContent)
const $ = (id) => document.getElementById(id)

// The fault picker.
$("faults").addEventListener("click", (event) => {
  const button = event.target.closest("button")
  if (!button) return
  for (const b of $("faults").children) b.setAttribute("aria-pressed", b === button)
  const scene = data.scenes[button.value]
  $("path").innerHTML = path(scene)
  $("verdict").innerHTML = verdict(scene)
  $("open-demo").href = `/demo/?scenario=${button.value}`
})

// The day ends now, as it does in the demo these incidents link to.
const DAY = 24 * 60
const start = Date.now() - DAY * 60_000
const at = (minute) => new Date(start + minute * 60_000)
const clock = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" })
for (const t of document.querySelectorAll("time[data-minute]")) {
  const d = at(+t.dataset.minute)
  t.dateTime = d.toISOString()
  t.textContent = clock.format(d)
}

// The chart: each step's round-trip time on a log scale, with the incidents behind it.
const names = { web: "Web", dns: "DNS", internet: "Internet", isp: "ISP", gateway: "Gateway" }
const svg = $("day")

/** Six-hour marks in the visitor's time zone. */
function hours() {
  const marks = []
  const d = at(0)
  d.setMinutes(0, 0, 0)
  for (let i = 0; i <= 25; i++, d.setTime(d.getTime() + 3_600_000)) {
    const minute = (d - start) / 60_000
    if (d.getHours() % 6 === 0 && minute > 40 && minute < DAY - 40) marks.push([minute, clock.format(d)])
  }
  return marks
}

function draw() {
  const width = svg.clientWidth
  const [left, right, top, bottom] = [52, 64, 26, 250]
  const x = (minute) => left + (minute / DAY) * (width - left - right)
  const y = (ms) => bottom - (Math.log10(Math.max(ms, 1)) / 2.2) * (bottom - top)
  const out = []
  for (const ms of [1, 10, 100]) {
    out.push(`<path class="grid" d="M${left} ${y(ms)}H${width - right}"/><text x="${left - 8}" y="${y(ms) + 4}" text-anchor="end">${ms} ms</text>`)
  }
  for (const i of data.incidents) {
    const main = i.pattern === "isp_down"
    out.push(`<rect class="${i.severity}${main ? " main" : ""}" x="${x(i.minute)}" y="${top}" width="${Math.max(4, x(i.minute + i.minutes) - x(i.minute))}" height="${bottom - top}"/>`)
    if (main) out.push(`<text class="main" x="${x(i.minute)}" y="16" text-anchor="middle">${clock.format(at(i.minute))}, provider down</text>`)
  }
  const marks = hours()
  for (const [minute, label] of width < 700 ? marks.filter((_, i) => i % 2 === 0) : marks) {
    out.push(`<text x="${x(minute)}" y="276" text-anchor="middle">${label}</text>`)
  }
  let below = -Infinity
  for (const [hop, name] of Object.entries(names)) {
    const points = data.series[hop]
    let pen = "M"
    let d = ""
    points.forEach((ms, i) => {
      if (ms == null) return void (pen = "M") // A step that stopped answering leaves a gap.
      d += `${pen}${x((i * DAY) / points.length).toFixed(1)} ${y(ms).toFixed(1)}`
      pen = "L"
    })
    // Labels run top to bottom; push one down if it would touch the one above.
    below = Math.max(y(points.findLast((ms) => ms != null)) + 4, below + 14)
    out.push(`<path class="line ${hop}" d="${d}"/><text x="${width - right + 8}" y="${below}">${name}</text>`)
  }
  svg.innerHTML = out.join("")
}
new ResizeObserver(draw).observe(svg)
