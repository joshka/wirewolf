# Building and releasing the Mac app

## Building

The app is built from the repo with [Tauri](https://tauri.app) 3, which is in alpha, so the
CLI version is pinned; it isn't on crates.io.

```sh
cargo install tauri-cli --version 3.0.0-alpha.5
cd crates/wirewolf-app
cargo tauri build
```

That needs Rust, Node, and pnpm (the dashboard is built along the way, as for `wirewolf-web`).
The result is `target/release/bundle/macos/Wirewolf.app` and a `.dmg` beside it, in
`target/release/bundle/dmg/`. An app you build yourself opens normally on the same Mac.

A build from this repo's workflow artifacts is blocked like any other download, and
[opened the same way](app.md#opening-it-the-first-time).

For a quick run without a bundle, `cargo run -p wirewolf-app` (or `cargo tauri dev`) starts the
app from the build directory. Notifications need a bundle, so they are the one thing that
doesn't work this way. `cargo run -p wirewolf-app -- --demo` shows scripted data instead of
probing the network, with `--scenario <id>` to pick the scene (`healthy`, `isp_outage`, …, the
same ids as `wirewolf serve --demo`).

## Releasing

The `.dmg` on a GitHub release is built and signed on the maintainer's Mac, then uploaded. It is
signed with a self-signed certificate and isn't notarized, because notarization needs a paid Apple
Developer account. The server release doesn't wait for any of this.

1. Check out the tag `v<version>`, and build the `.dmg` (Apple silicon and Intel in one):

   ```sh
   crates/wirewolf-app/package-release.sh
   ```

   It needs what [building the app](#building) needs, the icons (`git lfs pull`), and both
   Rust targets: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.

2. Upload it, once the tag's GitHub release exists:

   ```sh
   gh release upload v<version> \
     target/universal-apple-darwin/release/bundle/dmg/Wirewolf_<version>_universal.dmg{,.sha256}
   ```

   That is the last step. [joshka/homebrew-tap](https://github.com/joshka/homebrew-tap) looks for a
   new `.dmg` every hour and updates the `wirewolf-app` cask itself.

## The certificate

The certificate is called `qwertty-term release signing`: it is the one that signs the maintainer's
[qwertty-term](https://github.com/joshka/qwertty-term). macOS and Homebrew look at the app's
identifier as well as the certificate, so the two apps stay apart. It doesn't get the app past macOS's block on
the first launch: people still have to click **Open Anyway** once
([how](app.md#opening-it-the-first-time)). It is there so that they only do it once. Homebrew
carries that approval over to a new version only if both versions have the same signer. An ad hoc
signature, which needs no certificate, is different for every build, so each upgrade would be
blocked again.

- **Use the same certificate for every release.** With a new one, everyone has to approve the app
  again. Keep a copy of the certificate and its key somewhere other than the Mac that signs.
- **Never put the key in the repo.** Anyone who has it can sign an app that passes for an upgrade.
- **Someone who downloads each version in a browser** has to approve each one, whatever the
  certificate.

To try the packaging without the certificate, run `crates/wirewolf-app/package-release.sh -`.

The command-line binaries aren't signed with it. Homebrew, `cargo binstall`, and `curl` don't mark
what they download as coming from the internet, so macOS doesn't block those.

## With an Apple Developer account

`.github/workflows/app.yml` can instead build, sign, notarize, and attach the app for each tag. It
does nothing beyond a workflow artifact until its secrets, listed at the top of that file, are set
up. Changing to an Apple certificate changes the signer, so Homebrew won't carry approvals over that
one upgrade, but macOS opens a notarized app without needing one.
