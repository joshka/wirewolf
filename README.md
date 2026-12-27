# wirewolf

Network diagnostics you can point a browser at.

wirewolf is a small self-hosted service for people with flaky home internet. Run it on a home
server, NAS, or laptop, open it in a browser, and it answers three questions: **is the network
broken, where, and since when?**

Every 30 seconds it probes the path from your machine outward (host → gateway → ISP → internet →
DNS → web) and blames the first hop that breaks. It keeps the results: latency and packet loss for
each hop, speed tests, and a list of incidents with their start and end. You can look back at what
your connection did last night or last month, and send your ISP a report.

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="https://github.com/joshka/wirewolf/releases/download/v0.3.0/now-isp-outage.png">
  <img src="https://github.com/joshka/wirewolf/releases/download/v0.3.0/outage-verdict.gif" alt="The dashboard as an ISP outage starts: the verdict turns from healthy to down, and its checks show the router answering, the provider's first router marked as the cause, and everything after it skipped">
</picture>

*Demo data.* **[Try the demo in your browser](https://wirewolf.joshka.net/demo/)**, with nothing to
install.

## Features

- **One verdict.** Healthy, degraded, or down, with the hop to blame, how confident it is, and a
  suggested fix. Failures after the first break are shown as collateral, not as more problems.
- **The whole path.** Gateway RTT and loss, the ISP's edge router (by ICMP TTL), TCP to anycast
  internet hosts over IPv4 and IPv6, your resolvers compared with public ones, captive portal and
  TLS checks, and path MTU.
- **Your own targets.** Watch a NAS, router admin page, printer, or Pi-hole with `tcp://`,
  `https://`, `ping://`, or `dns://` checks. A `critical` target can open incidents.
- **Incidents.** Opened and closed automatically, with the evidence kept as it was and a
  copyable report for your ISP.
- **History.** Every sample is kept for 62 days, hourly summaries for two years, and daily
  summaries for good. Charts go back up to 90 days, and history, incidents, and speed tests
  export as CSV.
- **Speed tests.** Scheduled and on demand, against Cloudflare or Ookla's speedtest.net servers,
  with a bufferbloat grade. Built in; no external CLI.
- **Ask an AI.** A compact, redacted summary of what wirewolf measured, ready to paste into a
  chat assistant.
- **Opens during an outage.** The dashboard is embedded in the binary and loads nothing from a
  CDN.
- **A Mac app.** The same dashboard in a native window, with a status item in the menu bar,
  notifications, and a Dock badge for open incidents ([docs/app.md](docs/app.md)).
- **A terminal UI and a one-shot check.** `wirewolf tui` for a terminal dashboard, `wirewolf
  check` for scripts, with exit codes.
- **Sign-in when you want it.** Reads are open on your LAN by default; changing settings needs
  OIDC or a trusted reverse-proxy header.

## A report for your ISP

The connection report covers the last 7 or 30 days: which problems were on the provider's side,
how long they lasted, speeds against your plan, and how it was all measured. Print it, or copy it
as text into a support chat.

![The connection report: outages on the provider's side, speeds against the plan, and a table of what kept going wrong and whose side it was on](https://github.com/joshka/wirewolf/releases/download/v0.3.0/connection-report.png)

## Compared with other tools

| Tool | What it's for | How wirewolf differs |
|---|---|---|
| [Uptime Kuma](https://github.com/louislam/uptime-kuma) | Whether your sites and services are up, with status pages and over 90 kinds of notification | Checks the connection itself and says which part failed. If you run a homelab, you may want both |
| [Speedtest Tracker](https://github.com/alexjustesen/speedtest-tracker) | Scheduled Ookla speed tests, with charts | Runs speed tests too, and checks the connection every 30 seconds between them |
| [SmokePing](https://oss.oetiker.ch/smokeping/) | Detailed latency and packet loss graphs for the targets you configure | Works out the path without a config file, and turns bad spells into a list of incidents |
| [PingPlotter](https://www.pingplotter.com/) | Graphs of every router between your computer and a site, in a Windows or Mac app | Runs on a home server and shows six steps instead of every router |

wirewolf measures from the machine it runs on, so a wired server won't notice a Wi-Fi problem.

## Quick start

### Homebrew

On macOS or Linux, from [joshka/homebrew-tap](https://github.com/joshka/homebrew-tap):

```sh
brew install joshka/tap/wirewolf
brew services start wirewolf
```

Then open `http://localhost:7465`. The service starts again when you log in. Other devices on your
network can open the dashboard too; [docs/deploy.md](docs/deploy.md#homebrew) says how to change
that, and where the config and history are.

### Docker

With [compose.yaml](compose.yaml):

```sh
curl -LO https://github.com/joshka/wirewolf/raw/main/compose.yaml
docker compose up -d
```

Or with `docker run`:

```sh
docker run -d --name wirewolf --restart unless-stopped --network host \
  --cap-drop ALL --cap-add NET_RAW --read-only --security-opt no-new-privileges \
  -v wirewolf:/data ghcr.io/joshka/wirewolf
```

Then open `http://<host>:7465`. Host networking matters: on a bridge network the "gateway"
wirewolf sees is Docker's bridge, not your router. [docs/deploy.md](docs/deploy.md) explains these
options and how to expose wirewolf safely.

### A binary

[Releases](https://github.com/joshka/wirewolf/releases) from 0.3.0 on have archives for Linux
(x86_64 and aarch64, glibc 2.35 or newer) and macOS (Apple silicon and Intel). 0.2.0 and earlier
have none, so use Docker or `cargo install` for those. Unpack an archive and run it:

```sh
tar -xzf wirewolf-v*.tar.gz && cd wirewolf-v*/
./wirewolf serve
```

With [cargo-binstall](https://github.com/cargo-bins/cargo-binstall), `cargo binstall wirewolf`
fetches the same archive. To keep it running, [docs/deploy.md](docs/deploy.md#linux-without-docker)
has a systemd unit and the one `setcap` line that lets the ISP probes work without root.

### From source

```sh
cargo install wirewolf
wirewolf serve
```

The published crate includes the built dashboard, so this needs only Rust 1.100 or newer.
Building from a checkout compiles the dashboard too, which takes [Node](https://nodejs.org/)
and [pnpm](https://pnpm.io/).

### Just check, once

```sh
wirewolf check
```

This runs one probe cycle on this machine, prints the verdict and each hop, and exits `0`
healthy, `1` degraded, `2` down, `3` if a server given with `--url` can't be reached, or `4`
unknown. No server, no history.

### As a Mac app

The dashboard in a native window, with a status item in the menu bar and notifications:

```sh
brew install --cask joshka/tap/wirewolf-app
```

Or download the `.dmg` from the [latest release](https://github.com/joshka/wirewolf/releases/latest)
and drag Wirewolf to Applications.

The app isn't notarized, so macOS blocks it the first time. Open it, close the warning, then click
Open Anyway in System Settings → Privacy & Security.

[docs/app.md](docs/app.md) has the rest.

<img src="https://github.com/joshka/wirewolf/releases/download/v0.3.0/mac-app.png" width="600" alt="The Mac app: the same dashboard in a native window, showing a healthy network">

### Try it without probing anything

The [demo](https://wirewolf.joshka.net/demo/) runs in your browser. To run the same one yourself:

```sh
wirewolf serve --demo
```

Serves scripted data with a day of history and a scenario switcher (Wi-Fi loss, ISP outage, DNS
down, captive portal, bufferbloat, flapping).

## Configuration

Everything works with no config file. To change targets, thresholds, or the speed test schedule,
start from the fully commented defaults:

```sh
wirewolf config default > wirewolf.toml
```

The dashboard's Settings page shows the effective config and where each value came from, and can
edit it when you're allowed to.

## Documentation

The docs are at [wirewolf.joshka.net/docs](https://wirewolf.joshka.net/docs/), and in the dashboard
under **Docs**, where they work while your internet is down. The files are in [docs/](docs/README.md):

- [Getting started](docs/guide.md) and [reading verdicts](docs/verdicts.md)
- [Installing on a server](docs/deploy.md), [configuration](docs/configuration.md), and
  [sign-in](docs/sign-in.md)
- [Command line](docs/cli.md), [config file](docs/config.md), and [API](docs/api.md) reference
- [Dashboard development](docs/ui.md) and [design](docs/design.md): how wirewolf is built, and why
- [Changelog](CHANGELOG.md) and [contributing](CONTRIBUTING.md)

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without
any additional terms or conditions.
