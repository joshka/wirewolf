# Sign-in and access

Anyone on your network can open a wirewolf server's dashboard, but nobody can change its settings until
you set up a way to sign in. The Mac app needs none of this.

There are two ways to sign in: through an identity provider with [OIDC](#oidc), or through a
[reverse proxy](#trusted-headers-from-a-reverse-proxy) that already signs people in. On a network where
you trust everyone, `auth.allow_unauthenticated_writes = true` lets anyone change settings instead.

## Who can see and change what

- **Reads** are open to anyone who can reach the port unless `auth.require_for_reads`. Readers who
  can't change settings don't see `[auth]`, the config file path, or the unredacted AI brief.
- **Writes** are off until a sign-in method is configured, or `auth.allow_unauthenticated_writes`.
- **Host names.** wirewolf answers to IP addresses, `localhost`, single-label names, and local
  names (`.local`, `.lan`, `.home.arpa`, `.internal`, `.ts.net`). Behind a reverse proxy with a
  public name, add it to `server.allowed_hosts` (the OIDC `redirect_url` host is added for you).
  Other names get `421`; that stops DNS rebinding, where a web page points its own name at your
  server to read the API.
- **Targets** may point anywhere on the LAN, but never at cloud metadata addresses
  (`169.254.0.0/16`, `fd00:ec2::254`).

## OIDC

[Configuring with environment variables](deploy.md#configuring-with-environment-variables) has a complete
example.

List who may sign in with `auth.allowed_emails` or `auth.allowed_groups`. With both empty,
wirewolf refuses to start, because with a public issuer (Google, Microsoft) anyone with an account
could change settings. Set `auth.allow_any_user = true` if your issuer only has your own users.

Emails count only when the issuer marks them verified (`email_verified: true`); some issuers
leave the claim out and let users set any address.

Sessions live in an encrypted cookie and can't be revoked one at a time: signing out deletes the
cookie from that browser, but a copied cookie works until `auth.session_ttl` runs out. Removing
someone from `allowed_emails` or `allowed_groups` ends their session once wirewolf restarts. To
sign everyone out, stop wirewolf, delete `auth.session_key_file`, and start it again.

## Trusted headers from a reverse proxy

`[auth.trusted_header]` believes `user`, `email`, `name`, and `groups` headers from the addresses
in `proxies` only. Two things to get right:

- **The proxy must set or strip every configured header**, not just the user. If it sets
  `Remote-User` but passes a client's own `Remote-Groups` through, anyone it signs in can claim a
  group in `auth.allowed_groups`. Configure the proxy to remove these headers from incoming
  requests.
- **Keep `proxies` narrow.** With `--network host`, `127.0.0.1` trusts every process on the
  host, and a Docker bridge range trusts every container on it. List the proxy's own address.

## Sign-in problems

- **wirewolf refuses to start with an OIDC issuer set**: list who may sign in with
  `auth.allowed_emails` or `auth.allowed_groups`, or set `auth.allow_any_user = true` if your
  issuer only has your own users. `issuer`, `client_id`, `client_secret`, and `redirect_url` are
  all required.
- **"Sign-in failed: … is not in auth.allowed_emails or auth.allowed_groups"**: add that email or
  one of its groups.
- **"no sign-in in progress (expired, or cookies are blocked)"** or **"state mismatch"**: start
  again from the sign-in button in the same browser, and check that cookies aren't blocked. Open
  wirewolf at the same host name as `auth.redirect_url`, so the cookie set before sign-in comes
  back with the callback.
- **Sign-in finishes but you're still signed out**: with an `https://` redirect URL the session
  cookie is marked secure, and browsers only send it over HTTPS. Open wirewolf through your
  proxy's HTTPS address, not its plain-HTTP port.
- **`421 Misdirected Request`**: you reached wirewolf by a public host name it doesn't know. Add
  it to `server.allowed_hosts`.
- **"writes are off"**: no sign-in method is configured. Configure `[auth]`, or set
  `auth.allow_unauthenticated_writes = true` on a network you trust.
- **A trusted-header setup doesn't sign anyone in**: requests must come from an address in
  `auth.trusted_header.proxies`. With a Docker bridge between proxy and wirewolf, that's the
  proxy container's address, not `127.0.0.1`.
