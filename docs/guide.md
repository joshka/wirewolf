# Getting started

wirewolf checks your internet connection one step at a time, from this machine out to the web,
and tells you which step is broken and since when.

## Reading the dashboard

Open the dashboard and look at the top of the **Now** page. The headline says what's wrong, or
that everything looks good. Below it is each check wirewolf made, in order, with the cause marked
and something to try.

If something is wrong now, find the headline in [Reading verdicts](verdicts.md). It explains what
each one means and what to do about it.

If everything is fine now but wasn't earlier, open **Incidents**. Each one keeps the measurements
from when it happened, so you can see what broke after it has fixed itself.

## Installing it

wirewolf runs on the machine you want to measure from. These all show the same dashboard:

| Where | How |
|---|---|
| A home server or NAS, watching around the clock | [Docker](deploy.md#docker) |
| A Mac or Linux machine, in the background | [Homebrew](deploy.md#homebrew), or [a systemd service](deploy.md#linux-without-docker) |
| The Mac you sit at, with a menu bar icon | [The Mac app](app.md) |
| Nowhere: just check once | `wirewolf check` [in a terminal](terminal.md#wirewolf-check) |

Then open `http://<host>:7465`. The Mac app opens its own window instead.

wirewolf measures from where it runs, so a server with a network cable won't notice a Wi-Fi
problem. To watch your Wi-Fi, run it on something that uses Wi-Fi.

You can also try the [demo](https://wirewolf.joshka.net/demo/), which runs in your browser on
made-up data.

## Worth setting up

None of this is needed, and wirewolf works with no configuration at all.

- **[Your plan's speeds](speed-tests.md#your-plan)**, so speed tests show how much of what you pay
  for you get. Check [how much data they use](speed-tests.md#data-use) if your plan has a cap.
- **[Notifications](notifications.md)** when something breaks and when it's back.
- **[Targets](configuration.md#targets)**: your own things to watch, such as a NAS or a printer.
- **[Sign-in](sign-in.md)**, if you want to change settings from the dashboard of a server, or
  reach it from outside your home.

## Where to go next

- [How wirewolf works](concepts.md): the path it checks, how it picks a cause, and what opens an
  incident.
- [The dashboard](dashboard.md): what each page is for.
- [Incidents and reports](incidents.md): showing your provider what went wrong.
- [Troubleshooting](troubleshooting.md): when wirewolf itself doesn't do what you expect.
