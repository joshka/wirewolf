# Notifications

wirewolf can send a message when an incident opens, gets worse, or ends. Set it up in Settings →
Notifications, then press **Send test**.

The [Mac app](app.md#notifications) also shows its own notifications, with nothing to set up.

## On your phone, with ntfy

[ntfy](https://ntfy.sh) is a free app that shows messages sent to a topic.

1. Install the app and subscribe to a topic. Anyone who knows a topic's name can read it, so pick one
   that's hard to guess.
2. Put its address in **ntfy topic**, for example `https://ntfy.sh/my-wirewolf-x7k2`.
3. If the topic needs a password, put its access token in **ntfy token**.

## Slack, Discord, and others

Put an incoming webhook's URL in **Webhook**. Slack and Discord webhook URLs work as they are. For Home
Assistant, use a webhook automation, which receives the details below.

## Choosing what to hear about

- **Notify from** set to **Down only** leaves out slow or lossy spells.
- **When resolved** also sends a message when an incident ends.

## When the internet is down

A message to an internet service can't leave the house while the connection is down, and wirewolf
doesn't send it again later. To hear about outages as they happen, send to something on your own
network, such as an ntfy server or Home Assistant. **When resolved** still tells you afterwards.

Logs → Activity records whether each message was sent.

## In the config file

```toml
[notify]
ntfy = "https://ntfy.sh/my-wirewolf-x7k2"  # empty is off
ntfy_token = ""                            # for a protected topic
webhook = ""                               # a URL to POST JSON to; empty is off
min_severity = "degraded"                  # or "down" for outages only
resolved = true                            # also notify when an incident ends
```

The token and webhook URL are secrets. People who can't change settings don't see them, and they're
never logged.

## What a webhook receives

A JSON body: `{ event, text, content, host, instance, key, incident }`.

- `event` is `opened`, `worse`, `resolved`, `stopped`, or `test`.
- `text` and `content` both hold the message, for Slack and Discord.
- `key` names the incident, for example `ww-7f3a9c2e/inc-4`. It's the same in every message about that
  incident, so you can match a `resolved` to its `opened`.
- `incident` is the whole [incident](api.md#shapes-abridged).

A restart of up to 10 minutes doesn't end an incident or announce it twice. After a longer stop you get
`stopped` instead of `resolved`, because nobody saw when it ended.
