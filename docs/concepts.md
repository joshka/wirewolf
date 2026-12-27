# How wirewolf works

Every 30 seconds, wirewolf checks each step between this machine and the web. The first step that
fails is the cause, because everything after it depends on it.

## The path

There are six steps, called hops, always in this order:

| Hop | What it is | How it's checked |
|---|---|---|
| **host** | The machine wirewolf runs on | Its network interface: whether it's up, its addresses, its port's speed and errors, and the largest packet it can send (MTU) |
| **gateway** | Your router | 20 pings, or connections to ports 53, 80, and 443 if pings aren't available |
| **isp** | The first router on your provider's side | Pings that expire after two steps, so the router there replies |
| **internet** | Large public services: Cloudflare, Google, and Quad9 | Connections on port 443, over IPv4 and IPv6, plus pings for information |
| **dns** | What turns names into addresses | Lookups through the resolvers this machine uses, compared with public ones |
| **web** | Real web traffic | A page that must come back untouched, a TLS handshake, and a few HTTPS sites |

Each hop is one of these:

| Status | Meaning |
|---|---|
| `pass` | Working |
| `warn` | Reachable, but slow or losing packets |
| `fail` | Not working |
| `skip` | Not checked, because an earlier hop failed |
| `not_applicable` | Doesn't apply here, such as IPv6 on a network without it |
| `pending` | Not measured yet |

You can also watch your own devices and services, called [targets](configuration.md#targets).

## How it picks the cause

wirewolf blames the **first** hop that fails and skips the rest. If your provider is down, you see one
failure, not four: the internet, DNS, and web hops can't work until the provider does.

If nothing has failed, it blames the first hop that's slow or losing packets. The limits are the
[thresholds](configuration.md#thresholds) in Settings.

A failing target changes the verdict only if you marked it critical, and only when the path itself is
healthy. If the path is broken, that explains the target too.

## Incidents

Two bad checks in a row open an [incident](incidents.md), and two good ones close it. An incident keeps
a copy of the measurements from its worst point.

## What it can't see

- **Other machines.** wirewolf measures from where it runs. A server on a cable won't notice bad
  Wi-Fi.
- **Inside your router.** When the router's DNS fails, wirewolf can't tell the router's fault from
  the provider's behind it. It says so instead of guessing.
- **Inside your provider's network.** It can tell that the fault is past your router, not which part
  of the provider's network has it.

## What it sends

wirewolf has no account and no telemetry, and your history stays on this machine. It contacts:

- the services it checks, which you can [change](configuration.md#what-wirewolf-checks)
- Cloudflare (`1.1.1.1`), to find out your public address
- the server that runs speed tests
- your sign-in provider and notification addresses, if you set them up
