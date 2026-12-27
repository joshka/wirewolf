# Logs

The Logs page has two tabs.

## Activity

What wirewolf noticed and did: the verdict changing, incidents opening and ending, speed tests,
settings saved, sign-ins, and notifications sent. It's kept with the rest of the history.

## Server logs

The server's own recent log lines, the same ones `docker logs` shows. Use them to find out why
wirewolf isn't behaving as you expect.

They name devices and addresses on your network, so only people who can change settings see them.
Passwords, tokens, and cookies are removed.

## Seeing more detail

**Filter** chooses how much is logged. It applies at once and is saved as `log.filter`. Start from a
preset:

| Preset | Filter | Adds |
|---|---|---|
| Normal | `info` | Startup, speed tests, and problems (the default) |
| Quiet | `warn` | Only warnings and errors |
| wirewolf detail | `info,wirewolf=debug` | A line per check: each hop's status and time |
| DNS detail | `info,wirewolf=debug,hickory_resolver=debug` | Each lookup, and which server answered |
| HTTP and TLS detail | `info,wirewolf=debug,reqwest=debug,rustls=debug` | Web checks and connections |
| Everything | `trace` | Thousands of lines a minute |

You can also write your own: a level (`error`, `warn`, `info`, `debug`, `trace`), optionally for one
module, in the syntax of `RUST_LOG`. If `RUST_LOG` is set when wirewolf starts, it wins until you change
the filter.
