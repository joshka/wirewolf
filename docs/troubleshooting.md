# Troubleshooting

This page is for when wirewolf itself doesn't do what you expect. For what a verdict means, see
[Reading verdicts](verdicts.md). For sign-in, see [Sign-in problems](sign-in.md#sign-in-problems).

## The ISP hop says "inferred"

Measuring the ISP's edge router needs to see ICMP "time exceeded" replies. On Linux that takes
either a raw socket or unprivileged ICMP (`net.ipv4.ping_group_range` covering wirewolf's group;
wirewolf checks at startup that time-exceeded replies arrive). Without either, wirewolf infers the ISP hop from whether the internet answers, and
the hop's evidence says `inferred from internet reachability (TTL probes need a raw socket)`. The
rest of the path still works.

- In Docker, keep `--cap-add NET_RAW` and run as the image's default user (see
  [deploy.md](deploy.md)).
- On Linux without a container, run as a user with `CAP_NET_RAW`, for example
  `sudo setcap cap_net_raw+ep "$(which wirewolf)"`, or allow unprivileged ICMP for its group,
  for example `sysctl net.ipv4.ping_group_range="1000 1000"`.
- A container that runs as a non-root user without `NET_RAW` can use unprivileged ICMP too:
  set the sysctl on the host with host networking, or pass
  `--sysctl net.ipv4.ping_group_range="0 2147483647"` in bridge mode.
- macOS delivers these replies to unprivileged sockets, so no extra setup is needed.

Separately, some ISP routers never send time-exceeded replies. Then the hop reads "edge router
silent — traffic flows" and passes as long as the internet answers.

## The gateway is a 172.x address and the router looks perfect

The container is on a Docker bridge network, so the gateway wirewolf sees is the bridge, not your
router. The host hop's evidence says so. Run with `--network host` (`network_mode: host` in
compose), which is what the provided `compose.yaml` does.

## IPv6 says "not applicable"

`probe.ipv6 = "auto"` (the default) tests IPv6 targets only when the host has a global IPv6
address. A host with no IPv6 isn't a failure: the IPv6 check reads `not_applicable`. When one
family works and the other doesn't, the internet hop warns with "IPv4 broken, IPv6 works" or
"IPv6 broken, IPv4 works". In Docker, use host networking so wirewolf sees the host's IPv6
addresses. Set `ipv6 = "on"` to test it anyway, or `"off"` to skip it.

## Other devices can't open the dashboard

- Use the server's address, not `localhost`: `http://<host>:7465`.
- A firewall on the server may block port 7465.
- `421 Misdirected Request` means you used a public host name wirewolf doesn't know. Add it to
  `server.allowed_hosts`.
- The Mac app's dashboard opens only in the app. Run [`wirewolf serve`](deploy.md) to share one.

## Settings can't be changed

The Settings page says why at the top. Usually no sign-in method is set up: see
[Who can see and change what](sign-in.md#who-can-see-and-change-what). A value marked **env** or
**flag** is set outside the config file and has to be changed there.

## Something is slow, but wirewolf says it's healthy

- wirewolf measures from the machine it runs on. If that one has a cable, it won't notice bad Wi-Fi.
- A problem shorter than a minute may not open an incident. Look for it in **History** with **max**
  selected.
- Your connection may only be slow when it's busy. Run a speed test and look at the
  [bufferbloat grade](speed-tests.md#bufferbloat-grade).

## Reporting a problem

[Open an issue](https://github.com/joshka/wirewolf/issues/new/choose). If a verdict was wrong, the text
from **Copy explanation** helps a lot. Check it for addresses you'd rather not share.
