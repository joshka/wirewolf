# Incidents and reports

An incident is a period when your network was degraded or down. wirewolf records each one with the
evidence, so you can show what happened after it's over.

## What opens an incident

wirewolf checks the network every 30 seconds. Two bad checks in a row open an incident, and two good
ones in a row close it, so a blip that a single check saw isn't recorded. The times are exact all
the same: an incident starts at the first bad check and ends at the first good one.

To ignore more blips, or catch shorter ones, change **Open after**, **Close after**, or the
[thresholds](configuration.md#thresholds) in Settings.

A failing target opens an incident only if it's marked critical.

## Looking at one incident

Open an incident to see the path as it was at its worst point, and a chart from 15 minutes before it
to 15 minutes after. Click a hop there to see that hop's evidence from the time.

- **Copy report** copies a plain-text account of the incident for your provider.
- **Ask an AI** makes [a summary](ask-ai.md) of that incident instead of the current state.

## Finding a pattern

**By pattern** groups incidents by the kind of problem, such as DNS only, ISP down, or Wi-Fi / LAN,
with how many there were and how long they lasted in total. Ten short incidents of one kind usually
have one cause. **Whose side** says whether that's likely your network or your provider, and says so
when wirewolf can't tell.

## The connection report

Incidents → **Connection report** covers the last 7 or 30 days on one page, for your provider's
support team:

- what kept going wrong
- outages on the provider's side, separate from problems on your own network
- total downtime
- speed tests against [your plan](speed-tests.md#your-plan), split into peak hours (weekdays 7–11 pm
  local time) and the rest. These are the peak hours the FCC uses to measure broadband in the US
- how it was measured: wired or Wi-Fi, how often, what was tested, and what counts as an incident

**Print** makes a paper copy or a PDF. **Copy as text** suits an email or a support chat.

Support will often ask whether you were on Wi-Fi. The report carries most weight when wirewolf runs
on a machine with a cable to the router.
