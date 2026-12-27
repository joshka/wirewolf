# Ask an AI

**Ask an AI** turns what wirewolf measured into a short text you can paste into a chat assistant, with
a request to explain the problem and suggest what to try. It's on the Now page and on each incident.

wirewolf doesn't send it anywhere. You can copy it, or open ChatGPT, Claude, Gemini, Perplexity, or
Grok from the menu beside **Copy**. If your internet is down, copy it and paste it from your phone.

## What's in it

The verdict, each hop with any checks that didn't pass, your targets, the latest five incidents, a day
of statistics for each hop, and the latest three speed tests. It's a few dozen lines:

```text
# wirewolf brief v1 · demo · 2026-10-24 12:23Z
verdict: DEGRADED (medium confidence) — Slow at your internet provider
blame: isp
...
## path (in order; the first hop that isn't pass is the break, later skips are collateral)
- isp [warn] 100.64.0.1 (AS64500 Example Fiber) — 29.1 ms, no loss · rtt=29.1ms jitter=22.1ms loss=0.0%
```

On an incident's page it describes that incident instead of now.

## What's left out

Your public IP addresses are replaced with placeholders such as `<public-ip-1>`. MAC addresses and the
names wirewolf looks up are left out. Addresses inside your home network stay, because they help explain
the problem.

If you can change settings, you can turn off **Hide public IP addresses**.

## From the terminal or the API

`wirewolf check --brief` prints the same text. The API serves it at
[`/api/v1/brief`](api.md#the-brief-15).
