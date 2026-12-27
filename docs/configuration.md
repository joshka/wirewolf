# Configuration

wirewolf needs no configuration. When you do want to change something, use the **Settings** page, a
config file, or environment variables.

## The Settings page

Settings shows each value and where it came from. Changes are written to the config file and apply from
the next check, except the few marked **restart**.

In the Mac app you can always change settings. On a server, nobody can until you set up
[sign-in](sign-in.md) or [turn it off](sign-in.md#who-can-see-and-change-what), because anyone on your
network can open the dashboard.

A value marked **env** or **flag** was set outside the file, and has to be changed there.

## The config file

wirewolf reads `wirewolf.toml` from the directory it runs in, or the file named by `--config` or
`WIREWOLF_CONFIG`. In Docker it's `/data/wirewolf.toml`; with Homebrew, `etc/wirewolf/wirewolf.toml`
under `$(brew --prefix)`.

Include only what you change. Everything else keeps its default:

```toml
[probe]
interval = "1m"

[speed]
plan_down_mbps = 500
plan_up_mbps = 50
```

[The config file reference](config.md) lists every key. `wirewolf config default` prints the same thing,
and `wirewolf config show` checks your file and prints the settings in effect.

If a setting is in more than one place, the last of these wins: the built-in default, the config file,
[environment variables](deploy.md#configuring-with-environment-variables), then command line flags.

## Targets

Targets are your own things to watch, alongside the path. Add them in Settings → Targets, or in the
file:

```toml
[[targets]]
name = "NAS"
check = "tcp://nas.local:445"
critical = true

[[targets]]
name = "Router admin"
check = "https://router.local"
verify_tls = false

[[targets]]
name = "Printer"
check = "ping://192.0.2.5"
```

| Check | Passes when |
|---|---|
| `tcp://host:port` | The port accepts a connection |
| `http://…` or `https://…` | The page answers with a status below 500 |
| `ping://host` | It answers a ping, or a common port if pings aren't available |
| `dns://server` | It answers a lookup |

`critical = true` makes a failing target change the verdict and open an incident. Without it, the target
shows as failing and nothing else changes.

`verify_tls = false` accepts a self-signed certificate.

## Thresholds

A hop that goes over a limit is degraded. Settings → Thresholds has limits for round-trip time, jitter
(how much it varies), and packet loss.

Raise a limit if a hop is always a little slow and that's normal for you, such as on satellite internet.
Not every hop uses every limit. The provider hop uses only loss, and only when the internet hop is losing
packets too, because routers along the way often ignore some pings.

## How long history is kept

| What | How long | Setting |
|---|---|---|
| Every measurement | 62 days | `storage.retention` |
| Hourly summaries | 2 years | `storage.hourly_retention` |
| Daily summaries | Forever | `storage.daily_retention` |
| Every measurement within an hour of an incident | As long as the hourly summaries | `storage.incident_detail` |

With the default settings that's about 2 MB a day of measurements, plus 7 MB a year of summaries.

## What wirewolf checks

You can change the path's own checks too: the internet services (`[[internet.targets]]`), the public
resolvers to compare with (`[[dns.resolvers]]`), the names it looks up (`[[dns.queries]]`), and the web
checks (`[web]`). Give a name an `expect` list to be told when a resolver returns the wrong address.
