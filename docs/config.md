# Config file

<!-- Generated from crates/wirewolf-core/src/default.toml by
     crates/wirewolf-cli/tests/cli_reference.rs. Don't edit by hand: run
     `WIREWOLF_BLESS=1 cargo test -p wirewolf-cli --test cli_reference`. -->

Every setting in `wirewolf.toml`, with its default. Your file needs only the ones you change. See
[Configuration](configuration.md) for where the file goes, and what overrides it.

## General

```toml
# wirewolf configuration
#
# Every key is optional: anything you leave out keeps the default shown here, so a config can
# be as short as one [[targets]] entry. The Settings page shows where each value came from.
#
# Every key can also be set with an environment variable named WIREWOLF_<SECTION>_<KEY>, which
# overrides this file: WIREWOLF_AUTH_ISSUER, WIREWOLF_PROBE_INTERVAL,
# WIREWOLF_AUTH_TRUSTED_HEADER_USER. Lists are comma-separated (WIREWOLF_AUTH_ALLOWED_GROUPS=a,b)
# or a TOML array; lists of tables such as [[targets]] take the TOML form. Settings from the
# environment can't be changed on the Settings page. The short names below (WIREWOLF_LISTEN …)
# and command line flags (`wirewolf serve --help`) still work and win over both.
#
# Durations are written like "30s", "5m", "1h", or "30d".
```

## `[server]`

```toml
[server]
# Address to serve the dashboard and API on. WIREWOLF_LISTEN, --listen.
listen = "0.0.0.0:7465"
# Host names to answer to, besides IP addresses, localhost, single-label names, local suffixes
# (.local, .lan, .home.arpa, .internal, .ts.net), and the host in auth.redirect_url. Add the
# name you use behind a reverse proxy, e.g. ["wirewolf.example.com"] or ["*.example.com"].
# Other names are refused, which stops DNS rebinding attacks. ["*"] turns the check off.
allowed_hosts = []
```

## `[probe]`

```toml
[probe]
# Time between probe cycles (at least 5s). WIREWOLF_INTERVAL, --interval.
interval = "30s"
# Test IPv6 targets: "auto" (when this host has a global IPv6 address), "on", or "off".
ipv6 = "auto"
# Measure the path MTU toward the internet with don't-fragment pings. Needs ICMP; runs every
# ten minutes.
path_mtu = true
# How much of each ping burst to keep for the latency charts: "band" (fastest, 95th percentile,
# and slowest ping) or "graded", which adds four more percentiles for a Smokeping-style chart
# and takes about a third more history storage.
spread = "band"
```

## `[internet]`

```toml
[internet]
# The internet hop is a TCP handshake to each target, over IPv4 and IPv6. Anycast addresses are
# best: they answer from nearby, so the RTT is your path, not the ocean.
port = 443
# Also ping each target with ICMP where the host allows it. Informational: some networks drop
# ICMP, so it never fails the hop.
icmp = true

[[internet.targets]]
name = "Cloudflare"
v4 = "1.1.1.1"
v6 = "2606:4700:4700::1111"

[[internet.targets]]
name = "Google"
v4 = "8.8.8.8"
v6 = "2001:4860:4860::8888"

[[internet.targets]]
name = "Quad9"
v4 = "9.9.9.9"
v6 = "2620:fe::fe"
```

## `[dns]`

```toml
[dns]
# Test the resolvers this host is configured with (/etc/resolv.conf). These decide the hop's
# status.
system = true
# Record types asked of every resolver.
record_types = ["A", "AAAA"]

# Public resolvers to compare against. They tell "my resolver is broken" apart from "DNS is
# blocked".
[[dns.resolvers]]
name = "Cloudflare"
address = "1.1.1.1"

[[dns.resolvers]]
name = "Google"
address = "8.8.8.8"

[[dns.resolvers]]
name = "Quad9"
address = "9.9.9.9"

# Names asked of every resolver. The first is the headline check. With `expect`, an A answer
# must contain one of the addresses, or the resolver is flagged as filtering or hijacking.
[[dns.queries]]
name = "one.one.one.one"
expect = ["1.1.1.1", "1.0.0.1"]

[[dns.queries]]
name = "www.google.com"
expect = []

[[dns.queries]]
name = "www.wikipedia.org"
expect = []
```

## `[web]`

```toml
[web]
# Must answer 204 over plain HTTP. Anything else means a captive portal or intercepting proxy.
captive_portal = "http://cp.cloudflare.com/generate_204"
# The TLS handshake and certificate check.
tls_host = "www.cloudflare.com"
# HTTPS sites that must answer (any status below 500 counts).
sites = ["https://www.google.com", "https://www.wikipedia.org", "https://github.com"]

# A hop above any of its limits is degraded. Loss is percent; times are milliseconds.
[thresholds.gateway]
rtt_warn_ms = 30.0
jitter_warn_ms = 30.0
loss_warn_pct = 10.0

# Only loss is used here, and only while the internet hop is lossy too (routers on the way
# rate-limit ICMP).
[thresholds.isp]
rtt_warn_ms = 150.0
jitter_warn_ms = 40.0
loss_warn_pct = 25.0

[thresholds.internet]
rtt_warn_ms = 150.0
jitter_warn_ms = 40.0
loss_warn_pct = 10.0

# Only the RTT of the system resolver is used.
[thresholds.dns]
rtt_warn_ms = 250.0
jitter_warn_ms = 40.0
loss_warn_pct = 10.0

# Applied to every [[targets]] entry.
[thresholds.targets]
rtt_warn_ms = 250.0
jitter_warn_ms = 40.0
loss_warn_pct = 10.0
```

## `[incidents]`

```toml
[incidents]
# Unhealthy cycles in a row before an incident opens, and healthy cycles in a row before it
# closes. At the default 30s interval, 2 means a blip under a minute isn't an incident. The
# incident's times still start and end at the first bad and first good cycle.
open_after = 2
close_after = 2
```

## `[speed]`

```toml
[speed]
# "cloudflare" or "ookla" (speedtest.net servers). WIREWOLF_SPEED_BACKEND, --speed-backend.
backend = "cloudflare"
# Average time between scheduled tests; "0" turns them off. Each gap varies by up to a quarter, so
# the tests cover different times of day. Each test moves about 1.25 MB per Mbps of
# download plus upload (about 2 GB on gigabit). WIREWOLF_SPEED_INTERVAL, --speed-interval.
interval = "6h"
# Ookla only: always use this speedtest.net server ("host:port"). Empty picks the fastest of the
# nearest few.
server = ""
# Parallel connections per direction, and how long each direction runs.
streams = 8
duration = "10s"
# The speeds you pay for, in Mbps. Results are shown as a share of these, and runs under 80% are
# flagged. 0 means not set.
plan_down_mbps = 0
plan_up_mbps = 0
```

## `[storage]`

```toml
[storage]
# SQLite history file. WIREWOLF_DB, --db.
db = "wirewolf.db"
# How long to keep every sample. 62 days always covers two whole calendar months, at about 2 MB a
# day for ten hops and targets every 30s. WIREWOLF_RETENTION, --retention.
retention = "62d"
# How long to keep hourly summaries (min, median, p95, max, loss per hop), which History uses for
# long ranges. About 7 MB a year. Never less than retention.
hourly_retention = "730d"
# How long to keep daily summaries; "0" keeps them forever. Under 1 MB a year.
daily_retention = "0"
# Keep every sample from an hour either side of each incident as long as the hourly summaries,
# so the evidence for an old incident keeps its detail.
incident_detail = true
```

## `[notify]`

```toml
[notify]
# Where to send a message when an incident opens, gets worse, or closes. Each channel is off while
# its URL is empty. Settings has a "Send test" button.
# An ntfy topic URL, such as "https://ntfy.sh/my-wirewolf", and an access token if it's protected.
ntfy = ""
ntfy_token = ""
# A URL to POST JSON to: { event, text, content, host, instance, key, incident }. Slack and Discord webhooks read
# `text` and `content`; Home Assistant can use the whole body.
webhook = ""
# The least severe incident that notifies: "degraded" or "down".
min_severity = "degraded"
# Also notify when an incident closes.
resolved = true
```

## `[log]`

```toml
[log]
# Which log lines to keep: a level (error, warn, info, debug, trace), optionally per module, as
# in RUST_LOG. For example "info,wirewolf_probe=debug". The Logs page can change it without a
# restart. WIREWOLF_LOG_FILTER; RUST_LOG, when set, wins at startup.
filter = "info"

# Sign-in. Reads (the dashboard, GET API, live events) are open unless `require_for_reads`.
# Writes (speed tests, settings) need a signed-in user. With no sign-in configured, writes are
# refused unless `allow_unauthenticated_writes = true`.
```

## `[auth]`

```toml
[auth]
# OIDC: register wirewolf as a confidential client with redirect URL
# https://<this server>/auth/callback, then fill in these four.
issuer = ""
client_id = ""
# Or WIREWOLF_AUTH_CLIENT_SECRET, or a file named by client_secret_file.
client_secret = ""
client_secret_file = ""
redirect_url = ""
scopes = ["email", "profile"]
# Who may sign in. With both empty, OIDC refuses to start unless allow_any_user = true, which
# lets in anyone the issuer signs in (any Google account, for a Google issuer).
allowed_emails = []
allowed_groups = []
allow_any_user = false
session_ttl = "7d"
session_key_file = "wirewolf-session.key"
require_for_reads = false
allow_unauthenticated_writes = false

# Behind a proxy that signs users in, trust its headers, but only from these addresses.
[auth.trusted_header]
user = ""        # for example "Remote-User"
email = ""       # "Remote-Email"
name = ""        # "Remote-Name"
groups = ""      # "Remote-Groups"
proxies = []     # ["127.0.0.1", "10.0.0.0/8"]

# Your own things to watch. Each gets a status on the Now page and its own history. A failing
# `critical` target degrades the verdict and opens incidents like any hop. Checks:
#
#   tcp://host:port      a TCP handshake
#   http://… https://…   a GET; any status below 500 counts. `verify_tls = false` for
#                        self-signed admin pages
#   ping://host          ICMP echo (TCP to common ports when ICMP is unavailable)
#   dns://server[:port]  the first [[dns.queries]] name, asked of that server
#
# [[targets]]
# name = "NAS"
# check = "tcp://nas.local:445"
# critical = true
#
# [[targets]]
# name = "Router admin"
# check = "https://router.local"
# verify_tls = false
#
# [[targets]]
# name = "Printer"
# check = "ping://10.0.0.5"
#
# [[targets]]
# name = "Pi-hole"
# check = "dns://pihole.local"
```
