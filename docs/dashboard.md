# The dashboard

The dashboard has a page for each question you might have. All of them update by themselves.

## Now

**Is it broken, where, and since when?** The headline is the [verdict](verdicts.md). Below it are:

- the checks behind the verdict, in order from this machine outwards, with the cause marked
- a chart of the last hour, with every hop's round-trip time and incidents shaded
- the path, with each hop's latest numbers
- your [targets](configuration.md#targets), the latest speed test, and recent incidents

**Ask an AI** makes [a summary to paste into a chat assistant](ask-ai.md). **Copy explanation**
copies the verdict and its checks as text.

## One hop

Click a hop in the path or the sidebar to see everything measured there: charts from 15 minutes to
2 days, its individual checks, the facts it found (addresses, ports, MTU), and the incidents that
blamed it. Targets have the same page.

A note is a possible risk in how something is set up, such as two ports on the same network. It never
changes the verdict or opens an incident.

The shaded band around the line shows how much pings varied. A steady line in a wide band means
most pings are fine and some are slow, which you'd notice on a call but not in an average.

## History

**What happened, and how often?** Round-trip time, packet loss, speed tests, and events share one
time axis, from the last 15 minutes to the last 90 days.

- **Drag on a chart** to zoom in. The arrow buttons (or `←` and `→`) move along, and **Back to
  live** (or `Esc`) returns to now.
- **avg, p95, max** choose how each point summarizes its slice of time. p95 is the value 95% of
  measurements were under, so it shows short bad spells that an average hides.
- **log, linear** choose the scale. Log keeps a 2 ms router and a 40 ms website readable together.
- **The table** under the first chart is the legend. Click a hop's name to hide it, or **only** to
  see it alone.

Ranges over two days use hourly summaries. Zoom in to two days or less to see every measurement,
for as long as [they're kept](configuration.md#how-long-history-is-kept).

The address in your browser includes the view, so you can bookmark it or send it to someone on your
network.

## Incidents

**When was it broken?** Every period the network was degraded or down, as a list or grouped by the
kind of problem. See [Incidents and reports](incidents.md).

## Speed

**Am I getting what I pay for?** The latest [speed test](speed-tests.md), a button to run one, and
past results against your plan.

## Logs

**What has wirewolf been doing?** An activity timeline, and [the server's own log](logs.md).

## Settings

Every setting that has a control, with where its value came from. Settings that differ from the
default are counted at the top, and **Changed** shows only those. See
[Configuration](configuration.md) for the rest.

## Saving data to a file

History, Incidents, and Speed have a **Download CSV** button. History saves the range on screen.
The same files are at `/api/v1/export/history.csv`, `incidents.csv`, and `speed.csv`; see the
[API](api.md#endpoints) for their columns.
