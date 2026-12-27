# Speed tests

wirewolf runs a speed test about every six hours, and whenever you press **Run now** on the Speed page.
The other checks pause while one runs.

The time between tests varies by up to a quarter, so over a few days they cover both busy and quiet
hours. To change it, set **Interval** in Settings → Speed tests. `0` turns scheduled tests off.

## Data use

A test runs flat out for about 20 seconds, so a faster connection uses more data: about 1.25 MB for
each Mbps of download plus upload.

| Connection | One test | A day, at every six hours |
|---|---|---|
| 100 Mbps down, 20 up | 150 MB | 600 MB |
| 1 Gbps down, 1 Gbps up | 2.5 GB | 10 GB |

If your plan has a data cap, set a longer interval, or `0` and run tests by hand. Each result shows how
much data it used.

## Your plan

Set **Plan download** and **Plan upload** in Settings → Speed tests to the speeds you pay for. Results
then show as a share of your plan, the chart draws the plan as a dashed line, and tests under 80% of it
are flagged.

Without a plan, tests under half your usual speed are flagged instead.

## Bufferbloat grade

The grade shows how much slower the connection responds while it's busy. A poor grade is why calls and
games stutter when someone else is downloading.

| Grade | Extra delay when busy |
|---|---|
| A+ | under 5 ms |
| A | under 30 ms |
| B | under 60 ms |
| C | under 200 ms |
| D | under 400 ms |
| F | 400 ms or more |

It happens when your router or modem queues up too much data. The fix is in the router: turn on *smart
queue management* (SQM), sometimes listed as QoS, `cake`, or `fq_codel`. A faster plan often doesn't
help.

## Test servers

Settings → Speed tests → **Backend** chooses who to test against:

- **Cloudflare** (the default) uses `speed.cloudflare.com`.
- **Ookla** uses the speedtest.net servers, and picks the fastest of those nearby. To always use one,
  set **Ookla server** to its `host:port`.

Each test measures the idle delay, then downloads and uploads for 10 seconds each over 8 connections at
once. **Streams** and **Duration** change that.

## If a result looks low

- wirewolf tests from the machine it runs on. Over Wi-Fi, you're measuring the Wi-Fi.
- A network port at 100 Mbps limits every test to under that. The host hop
  [warns about it](verdicts.md#port-or-cable).
- A small computer may not keep up with a very fast line.
- One low result can be a busy moment. Look at several over a few days.
