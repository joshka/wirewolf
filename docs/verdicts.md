# Reading verdicts

The verdict is the headline at the top of the dashboard, and what `wirewolf check` prints. Find
yours here to see what it means and what to try.

| Headline | Go to |
|---|---|
| Everything looks good | [Healthy](#healthy) |
| This machine has no working network connection | [No network connection](#no-network-connection) |
| Something about a port, such as its speed or errors | [Port or cable](#port-or-cable) |
| Can't reach the router | [Can't reach the router](#cant-reach-the-router) |
| Packet loss, or slow, on your local network | [Wi-Fi and local network](#wi-fi-and-local-network) |
| Your internet provider's connection is down | [Provider down](#provider-down) |
| The internet is unreachable | [Internet unreachable](#internet-unreachable) |
| Packet loss, or slow, at your provider or reaching the internet | [Slow or lossy internet](#slow-or-lossy-internet) |
| IPv6 (or IPv4) is broken | [Only IPv6 or IPv4 is broken](#only-ipv6-or-ipv4-is-broken) |
| DNS is failing | [DNS is failing](#dns-is-failing) |
| Slow in name lookups | [Name lookups are slow](#name-lookups-are-slow) |
| Web traffic is being intercepted | [Login page or proxy](#login-page-or-proxy) |
| Slow, or packet loss, in web requests | [Slow websites](#slow-websites) |
| One of your targets is unreachable or slow | [A target is failing](#a-target-is-failing) |
| macOS is blocking access | [macOS is blocking access](#macos-is-blocking-access) |
| Waiting for the first measurements | wirewolf has just started. Give it a few seconds |

The examples below are `wirewolf check` output from the demo, shortened.

## Severity and confidence

| Severity | Meaning |
|---|---|
| healthy | Everything passes |
| degraded | Something is slow or losing packets, or a critical target is failing |
| down | A step on the path has failed |
| unknown | Nothing has been measured yet |

Confidence says how sure wirewolf is about the cause, not how bad the problem is. It's high when
two or more checks of the same step agree, and lower when there's one check, when the step is only
slow, or when wirewolf had to work out a step's state from the others.

## Healthy

```text
HEALTHY: Everything looks good
The gateway, internet, DNS, and web checks all pass.
```

If something still feels slow, look at **History** for a hop that jumps around, and run a speed test
to check the [bufferbloat grade](speed-tests.md#bufferbloat-grade). If only one site or app is slow,
the problem is probably at their end.

## No network connection

This machine's network interface is off or has no address. Check that the cable is in or Wi-Fi is
connected. If it is, restart the router, which is usually what hands out addresses (DHCP).

## Port or cable

The network port on this machine works, but badly. The headline names the port and the fault:

- **Slow speed.** The port agreed on less than a gigabit, which limits every transfer. The usual
  cause is a damaged or old cable. Try another cable, then another port on the switch or router.
- **Half duplex.** Set both ends to negotiate automatically, then try another cable.
- **Errors.** Data arrives corrupted and is sent again. Replace the cable or change ports.
- **Link going up and down.** Reseat or replace the cable, and turn off Energy-Efficient Ethernet if
  your switch has the option.

**Two ports on the same network** is a note on the host, not a fault, so it doesn't change the
verdict or open an incident. Replies can leave by the wrong port, but the setup may be deliberate.
First check whether anything uses the second port, such as containers or virtual machines. If nothing
does, unplug it. If something does, give the port an address on a different network, or none.

## Can't reach the router

The router isn't answering, so nothing past it can be checked. Make sure it's on, and that this
machine's cable or Wi-Fi is connected to it. If other devices work, the problem is this machine's
connection. If none do, restart the router.

## Wi-Fi and local network

Packets are lost or slow between this machine and your router. Everything after the router looks bad
too, but it's only passing the problem on.

```text
DEGRADED: Packet loss on your local network (Wi-Fi or LAN)
Gateway is dropping 9% of packets; everything after it inherits that.

  [WARN] Gateway    192.168.1.1                         4.8 ms, 9% loss   <-- problem here
  [PASS] ISP        100.64.0.1 (AS64500 Example Fiber)  7.8 ms, 9% loss
```

Try these in order:

1. If this machine is on Wi-Fi, move it closer to the router, or plug in a cable. If the cable fixes
   it, the problem is the Wi-Fi signal or interference.
2. If it's already on a cable, try another one.
3. If it's slow without loss, look for something using the whole network, such as a large upload or
   a backup.

Your provider can't fix this one.

## Provider down

Your router answers, but nothing past it does. Later steps are skipped, because they can't work
until this one does.

```text
DOWN: Your internet provider's connection is down
The router answers, but traffic dies just beyond it on the provider's side.

  [PASS] Gateway    192.168.1.1                         1.4 ms, no loss
  [FAIL] ISP        100.64.0.1 (AS64500 Example Fiber)  100% loss   <-- problem here
  [SKIP] Internet   Cloudflare · Google · Quad9         skipped — ISP is down
```

1. Look at the lights on the modem or fibre box. Red or missing lights mean the line itself is down.
2. Check your provider's status page from your phone, off Wi-Fi.
3. Restart the modem, then the router.
4. If it stays down, call your provider. The incident's **Copy report** button gives you the times and
   measurements to read out.

If the confidence is low, wirewolf couldn't measure the provider's router directly. See
[The ISP hop says "inferred"](troubleshooting.md#the-isp-hop-says-inferred).

## Internet unreachable

Your router works, and may even reach your provider, but no internet service accepts a connection.
Restart the modem and router. If that doesn't help, contact your provider: the fault is likely
further into their network.

## Slow or lossy internet

Your local network is fine, but packets are slow or lost past the router. There are two common
causes, and a speed test tells them apart.

```text
DEGRADED: Slow at your internet provider
ISP is responding slowly (33.8 ms, no loss).
```

- **Something at home is using the whole connection.** Look for a big upload, download, or backup. If
  it's only slow while the line is busy, that's *bufferbloat*, and the speed test shows a grade for
  it. A router setting [usually fixes it](speed-tests.md#bufferbloat-grade).
- **Your provider's network is congested.** It's slow even when nothing at home is busy, often in the
  evening. The [connection report](incidents.md#the-connection-report) compares peak hours with the
  rest of the day.

## Only IPv6 or IPv4 is broken

The internet has two kinds of address, IPv4 and IPv6, and yours works over only one of them.

```text
DEGRADED: IPv6 is broken; IPv4 still works
Internet hosts answer over IPv4 but not over IPv6.
```

With IPv6 broken, most sites still load, because browsers fall back to IPv4. Some apps stall for a
few seconds first. This isn't packet loss, and it isn't your Wi-Fi: it's the router's IPv6 settings
or your provider.

1. Check the router's IPv6 settings, and restart it.
2. Check your provider's status page, or ask them whether IPv6 is working.
3. Until it's fixed, turning IPv6 off on the router stops the stalls.

With IPv4 broken, many sites won't load at all. Check the router's internet (WAN) settings and your
provider's status page.

## DNS is failing

DNS turns names like `example.com` into addresses. When it fails, websites look down even though the
connection works.

```text
DOWN: DNS is failing — the internet is reachable by IP
Hosts answer by IP address, but names don't resolve. Websites will look down.

DNS checks:
  [FAIL] System resolver: 192.168.1.1 — timed out after 4s (3 tries)
  [PASS] Cloudflare 1.1.1.1: example.com → 192.0.2.10 (11 ms)
```

If the public resolvers pass, as here, only yours is broken:

1. Restart the router, or whatever runs your DNS, such as a Pi-hole.
2. If it keeps happening, set the router's DNS server to a public one, such as `1.1.1.1`.

If every resolver fails, something is blocking DNS, or there's a wider fault with your connection.

wirewolf can't see where your router sends its lookups. When the router is the resolver that fails,
the fault may be the router's or your provider's.

## Name lookups are slow

Names resolve, but slowly, so every new site is slow to start. wirewolf asks public resolvers the
same question at the same time, and suggests switching only when one is clearly faster:

```text
DEGRADED: Slow in name lookups
This machine's resolver (192.168.1.1) took 453 ms; Cloudflare 1.1.1.1 took 12 ms.
```

If it stays faster over a few checks, set that resolver on the router or on this machine. You'd lose
any ad blocking or private names your current resolver provides.

When they're all slow, switching won't help. The delay is in the connection, or this machine is busy.
wirewolf can't tell those apart, so its confidence is low.

## Login page or proxy

The connection works, but something answers web requests in place of the site you asked for.

```text
DOWN: Web traffic is being intercepted

Web checks:
  [FAIL] Captive portal: expected 204, got 302 → login.hotspot.example (31 ms)
```

On hotel or guest Wi-Fi, open a browser and any page, and the login page should appear. At home, check
for a proxy, a content filter, or a message from your provider, for example about an unpaid bill.

## Slow websites

Everything up to DNS is fine, but web pages take too long to answer. If every site is slow, run a
speed test. If only some are, it's those sites.

## A target is failing

The path to the internet is fine, but one of [your own targets](configuration.md#targets) isn't
answering. Check the device itself: its power, its cable, and the service on it. Click the target to
see when it last worked.

Only targets marked critical change the verdict.

## macOS is blocking access

macOS isn't letting wirewolf connect to devices on your network, so it can't check a target there. The
target itself may be fine. In System Settings → Privacy & Security → Local Network, turn on the app
that wirewolf runs in: Wirewolf, or your terminal.
