# In the terminal

Everything runs from one command, `wirewolf`. The [command line reference](cli.md) lists every flag.

## `wirewolf check`

Checks the network once from this machine, prints the verdict and each hop, and exits. It needs no
server and keeps no history:

```sh
wirewolf check
```

To ask a server that's already running instead, give its address:

```sh
wirewolf check --url http://wirewolf.lan:7465
```

The exit code is the severity, for scripts:

| Code | Meaning |
|---|---|
| `0` | Healthy |
| `1` | Degraded |
| `2` | Down |
| `3` | The server given with `--url` didn't answer |
| `4` | Unknown: nothing measured yet |

- `--json` prints the full result as JSON (the API's `Snapshot`).
- `--brief` prints [the summary for an AI assistant](ask-ai.md). From a server, it includes history and
  incidents. `--no-redact` keeps public IP addresses in it.

Output is colored in a terminal unless `NO_COLOR` is set.

## `wirewolf tui`

A terminal dashboard for a running server (`--url`, default `http://127.0.0.1:7465`). It loads
state over the API, follows live events, and reconnects when the connection drops.

| Key | Does |
|---|---|
| `1`–`4`, `Tab`, `Shift-Tab` | Now, History, Incidents, Speed |
| `←` `→` or `h` `l` | Pick a hop |
| `Enter` | Hop details (Now), toggle a hop (History), open an incident (Incidents) |
| `e` | Explain the verdict: every check in path order, what it saw, and what that means (Now, or an incident's evidence) |
| `i` | Jump to the open incident (Now) |
| `t` | Change the time range (History) |
| `Space` | Show or hide a hop (History) |
| `c` or `y` | Copy the incident report to the clipboard (Incidents) |
| `r` | Run a speed test |
| `s` | Switch demo scenario (demo mode only) |
| `?` | Help |
| `q` | Quit (or close a popup) |

## `wirewolf serve`

Runs the checks, keeps history, and serves the dashboard on port 7465. History goes in `wirewolf.db` in
the current directory unless you set `--db`. To keep it running, see [Installing on a
server](deploy.md).

- `--interval`, `--speed-interval`, `--retention`, and other flags override the config file.
- `--read-only-settings` stops the dashboard changing settings.
- `--demo` serves made-up data instead of checking anything. Pick what's wrong in the sidebar, or with
  `--scenario` and one of `healthy`, `wifi_loss`, `wifi_jitter`, `isp_outage`, `dns_down`, `ipv6_broken`,
  `captive_portal`, `bufferbloat`, `slow_link`, or `flapping`.

## `wirewolf config`

`wirewolf config default` prints [every setting with its default](config.md), ready to save as a config
file. `wirewolf config show` checks your config and prints the settings in effect, with passwords hidden.
