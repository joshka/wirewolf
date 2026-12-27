//! The wire model shared by the engine, the API, and every client.
//!
//! These types are serialized as-is by the JSON API (`docs/api.md`). Field names are
//! `snake_case`, enums are lowercase strings, and timestamps are RFC 3339 strings. Treat any
//! change here as an API change.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// The version of the API contract. Bump the minor for additive changes, the major for breaking.
pub const API_VERSION: &str = "1.13";

/// The outcome of a single check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Working as expected.
    Pass,
    /// Reachable but degraded (high latency, loss, slow DNS). Never counts as a failure.
    Warn,
    /// Broken.
    Fail,
    /// Not run because a prerequisite failed.
    Skip,
    /// Does not apply to this environment (for example, no IPv6, no proxy).
    NotApplicable,
    /// Not measured yet.
    Pending,
}

/// Where a hop sits on the path from wirewolf to the internet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HopKind {
    /// The machine wirewolf runs on: interface, address, MTU, CGNAT.
    Host,
    /// The default gateway (home router).
    Gateway,
    /// The ISP edge, beyond the gateway. Expanded into path hops when a fault is upstream.
    Isp,
    /// Internet reachability: TCP handshakes to anycast targets.
    Internet,
    /// Name resolution.
    Dns,
    /// HTTP/TLS reachability and captive-portal detection.
    Web,
}

/// One step in the path chain, with the evidence behind its status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hop {
    /// Stable identifier, used to query history (`host`, `gateway`, `isp`, `internet`, `dns`,
    /// `web`).
    pub id: String,
    pub kind: HopKind,
    /// Short display name, for example "Gateway" or "DNS".
    pub label: String,
    /// The address or name of the thing probed, for example `192.168.1.1`.
    pub target: Option<String>,
    pub status: Status,
    /// One-line human summary, for example "2.1 ms, no loss".
    pub summary: String,
    pub metrics: HopMetrics,
    /// Raw evidence for the detail drawer.
    pub evidence: Vec<Evidence>,
    /// Individual sub-checks (for example each anycast target, or each resolver).
    pub checks: Vec<Check>,
    /// The host's physical network ports, on the `host` hop only (API 1.6). Empty elsewhere,
    /// and in snapshots saved before 1.6.
    #[serde(default)]
    pub interfaces: Vec<Interface>,
    /// Things worth knowing that aren't faults (API 1.13). They never affect the hop's status
    /// or the verdict. Empty in snapshots saved before 1.13.
    #[serde(default)]
    pub notes: Vec<Note>,
}

/// A possible risk in how a hop is set up, as opposed to a measured problem (API 1.13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// What was noticed and where, in the style of a check name, for example `eth0 eth1 subnet`.
    pub name: String,
    /// One line, for example "eth0 and eth1 are both on 192.0.2.0/24".
    pub summary: String,
    /// Why it can matter.
    pub detail: String,
    /// What to do about it, if anything.
    pub hint: Option<String>,
}

/// One physical network port on the host, connected or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interface {
    /// The physical port name, for example `eth1` or `en0`.
    pub name: String,
    /// The device that holds the addresses when it isn't the port itself, for example a
    /// Synology `ovs_eth0` bridge in front of `eth0`.
    pub via: Option<String>,
    /// Carries the default route.
    pub default_route: bool,
    /// A link partner is connected (carrier). False for an unplugged port.
    pub link: bool,
    pub wireless: bool,
    /// The negotiated speed, when the link is up and the OS reports it.
    pub speed_mbps: Option<u64>,
    /// `full` or `half`, when reported.
    pub duplex: Option<String>,
    /// CIDR strings, IPv4 then IPv6.
    pub addresses: Vec<String>,
    /// Counters since boot, when the OS exposes them.
    pub rx_errors: Option<u64>,
    pub tx_errors: Option<u64>,
    pub rx_dropped: Option<u64>,
    pub tx_dropped: Option<u64>,
    /// Link up/down transitions since boot.
    pub carrier_changes: Option<u64>,
}

/// Latency and loss for a hop. `None` means not measured.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct HopMetrics {
    pub rtt_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    /// Packet or handshake loss, 0.0 to 100.0.
    pub loss_pct: Option<f64>,
    #[serde(flatten)]
    pub spread: Spread,
}

/// How a burst of pings spread out, beyond the median in `rtt_ms`. Absent where a hop sends one
/// probe, and in history from before 1.10. The percentiles between the min and the p95 are only
/// kept with `probe.spread = "graded"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Spread {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_min_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_p10_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_p25_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_p75_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_p90_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_p95_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_max_ms: Option<f64>,
    /// Probes sent in the burst.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<u16>,
}

impl Spread {
    /// Drops the percentiles only the graded smoke chart draws.
    pub fn without_grades(self) -> Self {
        Self { rtt_p10_ms: None, rtt_p25_ms: None, rtt_p75_ms: None, rtt_p90_ms: None, ..self }
    }
}

/// A key/value fact shown in the detail drawer, for example `mtu = 1500`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub key: String,
    pub value: String,
}

/// A sub-check within a hop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub status: Status,
    pub detail: String,
    pub rtt_ms: Option<f64>,
}

/// The overall health classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Healthy,
    Degraded,
    Down,
    /// Nothing could be measured (for example, the probes themselves failed to run).
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

/// The plain-English diagnosis of a snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    pub severity: Severity,
    /// One line, for example "DNS is failing — the internet is reachable by IP".
    pub headline: String,
    /// A sentence or two of explanation.
    pub detail: String,
    /// The hop blamed for the problem, if any. Downstream failures are collateral.
    pub blame: Option<String>,
    pub confidence: Confidence,
    /// What to try next.
    pub fix_hint: Option<String>,
    /// How the verdict was reached, for example "12 probes over 4s to 3 targets".
    pub method: String,
    /// Where the problem is and what that means for the reader, for example "The loss starts
    /// inside your home; your internet provider isn't the cause." Added in 1.8; `null` from
    /// older servers and while waiting for the first measurements.
    #[serde(default)]
    pub bottom_line: Option<String>,
    /// Why the confidence is what it is, in a sentence. Added in 1.8.
    #[serde(default)]
    pub confidence_reason: Option<String>,
    /// The checks behind the verdict, in path order, then any critical target that decided it.
    /// Added in 1.8; empty from older servers.
    #[serde(default)]
    pub steps: Vec<Step>,
    /// Consecutive probe cycles with this severity, counting this one. Added in 1.8; `null`
    /// from older servers and in one-off checks.
    #[serde(default)]
    pub held_cycles: Option<u32>,
    /// The kind of problem, when it matches a known one, so incidents can be grouped. Added in
    /// 1.12; `null` from older servers, when healthy, and for problems that match none.
    #[serde(default)]
    pub pattern: Option<Pattern>,
}

/// A known kind of problem, named by what still works and what doesn't (API 1.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    /// IPv6 fails to every internet service while IPv4 works.
    Ipv6Broken,
    /// IPv4 fails to every internet service while IPv6 works.
    Ipv4Broken,
    /// Name lookups fail while the internet answers by IP, or are slow while another resolver is
    /// clearly faster.
    DnsOnly,
    /// Loss or delay starts between this machine and the router.
    WifiLocal,
    /// Nothing answers past the router.
    IspDown,
    /// The router and the provider answer, but no internet service does.
    InternetDown,
    /// Web requests are intercepted, usually by a login page.
    Portal,
    /// The internet is slow or lossy past the router.
    Congestion,
    /// This machine's own port or cable: speed, duplex, errors, or flapping.
    PortLink,
    /// A value from a newer server.
    #[serde(other)]
    Other,
}

/// One check behind a verdict, worded for someone who doesn't know networking (API 1.8).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// The hop id (`gateway`, …) or target id (`target:nas`) this step is about.
    pub hop: String,
    pub status: Status,
    pub role: StepRole,
    /// The check as a question, for example "Can it reach your router?".
    pub question: String,
    /// What it was checked against, for example "gateway 192.0.2.1".
    pub subject: Option<String>,
    /// What wirewolf did, for example "Sent 20 pings to the router".
    pub did: String,
    /// What came back, for example "3 of 20 lost (15%); replies in 6.2 ms".
    pub saw: String,
    /// The limit it was judged against, for example "10% loss, 30 ms". `null` when there's none.
    pub limit: Option<String>,
    /// What the result tells the reader.
    pub means: String,
}

/// How a step contributed to the verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepRole {
    /// The first problem on the path: the verdict blames it.
    Cause,
    /// Wrong, but only because of the cause upstream of it.
    Collateral,
    /// Over a limit, but deliberately not counted (for example a router that answers pings
    /// slowly while traffic through it is fast).
    Excused,
    /// Fine.
    Pass,
    /// Not measured this cycle.
    Skipped,
}

/// The complete current state of the path at one moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub at: Timestamp,
    pub verdict: Verdict,
    /// In path order: host, gateway, isp, internet, dns, web.
    pub hops: Vec<Hop>,
    /// The incident open right now, if any.
    pub open_incident: Option<String>,
    /// User-configured targets (`[[targets]]` in the config), in config order. Added in 1.1;
    /// empty when none are configured.
    #[serde(default)]
    pub targets: Vec<Target>,
}

/// The latest result for one user-configured target, for example a NAS or a Pi-hole.
///
/// Its history is in `/history?hop=<id>`. Ids start with `target:` so they never collide with
/// hop ids.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Target {
    /// Stable identifier, for example `target:nas`.
    pub id: String,
    /// Display name from the config, for example "NAS".
    pub name: String,
    /// The configured check, for example `tcp://nas.local:445` (credentials removed).
    pub check: String,
    /// `tcp`, `http`, `https`, `ping`, or `dns`.
    pub kind: String,
    /// A failing critical target makes the verdict degraded and can open an incident.
    pub critical: bool,
    pub status: Status,
    /// One line, for example "TCP :445 in 1.8 ms".
    pub detail: String,
    pub rtt_ms: Option<f64>,
    pub loss_pct: Option<f64>,
}

/// One time-series point for a hop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub at: Timestamp,
    pub hop: String,
    pub status: Status,
    pub rtt_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub loss_pct: Option<f64>,
    #[serde(flatten)]
    pub spread: Spread,
    /// Set when this is a summary of every sample from `at` for this many seconds, rather than
    /// one measurement. Added in 1.11.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span_s: Option<u32>,
}

impl Sample {
    pub fn of(at: Timestamp, hop: impl Into<String>, status: Status, m: &HopMetrics) -> Self {
        Self { at, hop: hop.into(), status, rtt_ms: m.rtt_ms, jitter_ms: m.jitter_ms, loss_pct: m.loss_pct, spread: m.spread, span_s: None }
    }
}

/// A bufferbloat grade, from the latency increase under load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BloatGrade {
    #[serde(rename = "A+")]
    APlus,
    A,
    B,
    C,
    D,
    F,
}

impl BloatGrade {
    /// Grades by the increase of loaded over idle latency, using the common Waveform thresholds.
    pub fn from_increase_ms(increase: f64) -> Self {
        match increase {
            x if x < 5.0 => Self::APlus,
            x if x < 30.0 => Self::A,
            x if x < 60.0 => Self::B,
            x if x < 200.0 => Self::C,
            x if x < 400.0 => Self::D,
            _ => Self::F,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeedState {
    Running,
    Complete,
    Failed,
}

/// One throughput test run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeedRun {
    pub id: String,
    pub started: Timestamp,
    pub state: SpeedState,
    /// `cloudflare`, `ookla`, or `demo`.
    pub backend: String,
    /// Where the test ran against, for example "Cloudflare SYD".
    pub server: Option<String>,
    pub down_mbps: Option<f64>,
    pub up_mbps: Option<f64>,
    pub idle_latency_ms: Option<f64>,
    pub loaded_latency_ms: Option<f64>,
    pub bloat: Option<BloatGrade>,
    pub bytes_used: Option<u64>,
    /// 0.0 to 1.0 while running.
    pub progress: Option<f64>,
    pub error: Option<String>,
}

/// A period during which the verdict was not healthy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Incident {
    pub id: String,
    pub started: Timestamp,
    /// `None` while ongoing.
    pub ended: Option<Timestamp>,
    /// The worst severity seen during the incident.
    pub severity: Severity,
    pub headline: String,
    pub blame: Option<String>,
    /// The snapshot at the worst point, for the copyable report.
    pub evidence: Snapshot,
    /// The verdict's pattern at the worst point. Added in 1.12; `null` from older servers.
    #[serde(default)]
    pub pattern: Option<Pattern>,
}

/// Static information about this wirewolf instance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub version: String,
    pub api_version: String,
    /// `demo` or `live`.
    pub mode: String,
    /// Hostname of the machine wirewolf runs on.
    pub host: String,
    /// Available demo scenarios (empty in live mode).
    pub scenarios: Vec<Scenario>,
    /// The active demo scenario, if in demo mode.
    pub scenario: Option<String>,
    /// The oldest measurement kept, so a view of the last N days can tell "no problems" from
    /// "not watching yet" (1.7). `null` from older servers.
    #[serde(default)]
    pub monitoring_since: Option<Timestamp>,
    /// A random id for this install, kept in its database, so restarts and hostname changes
    /// don't change it (1.9). Notifications use it to make incident ids unique across installs.
    /// `null` from older servers and in demo mode.
    #[serde(default)]
    pub instance: Option<String>,
}

/// The effective configuration, from `GET /api/v1/config`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigView {
    /// The config file that was read, if any.
    pub path: Option<String>,
    /// Every setting, with defaults filled in and credentials removed. Same shape as the TOML
    /// file (`wirewolf config default`).
    pub config: crate::config::Config,
    /// Where each non-default setting came from, keyed by dotted path (for example
    /// `probe.interval`): `file`, `env`, or `flag`. Anything absent is a default.
    pub sources: std::collections::BTreeMap<String, crate::config::Source>,
    /// Whether `PUT /config` accepts edits (1.2). False with `--read-only-settings`. The auth
    /// layer may still refuse a write; see `GET /session`.
    #[serde(default)]
    pub editable: bool,
    /// The file edits are written to, created on first save (1.2).
    #[serde(default)]
    pub save_path: Option<String>,
    /// Settings that only change on restart, so the API won't edit them (1.2).
    #[serde(default)]
    pub restart_keys: Vec<String>,
    /// The built-in defaults, same shape as `config`, so clients can show what was changed
    /// (1.4).
    #[serde(default)]
    pub defaults: crate::config::Config,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scenario {
    pub id: String,
    pub name: String,
    pub description: String,
}

/// A live update, delivered over SSE with the variant name as the event name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Event {
    Snapshot(Snapshot),
    Sample(Sample),
    Speed(SpeedRun),
    Incident(Incident),
    /// Something wirewolf did or noticed (1.6).
    Activity(Activity),
}

impl Event {
    /// The SSE event name.
    pub fn name(&self) -> &'static str {
        match self {
            Event::Snapshot(_) => "snapshot",
            Event::Sample(_) => "sample",
            Event::Speed(_) => "speed",
            Event::Incident(_) => "incident",
            Event::Activity(_) => "activity",
        }
    }
}

/// What an [`Activity`] entry is about (1.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    /// The overall verdict changed severity.
    Verdict,
    /// An incident opened, got worse, or closed.
    Incident,
    /// A speed test started or finished.
    Speed,
    /// Settings were saved, or the log filter changed.
    Config,
    /// Someone signed in or out.
    Auth,
    /// What the probes can do here, for example whether ICMP is available.
    Probe,
}

/// One entry in the activity timeline, `GET /api/v1/activity` (1.6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Activity {
    /// Increases with every entry.
    pub id: u64,
    pub at: Timestamp,
    pub kind: ActivityKind,
    /// One line, for example "Incident inc-3 opened: DNS is failing".
    pub message: String,
    /// The incident or speed run this is about, if any.
    #[serde(default)]
    pub subject: Option<String>,
    /// Who did it, for changes people make. Shown only to visitors who can write.
    #[serde(default)]
    pub actor: Option<String>,
}

/// One server log line, `GET /api/v1/logs` (1.6). Credentials are removed before it's stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    /// Increases with every line; pass the last one seen as `after` to get only newer lines.
    pub seq: u64,
    pub at: Timestamp,
    /// `error`, `warn`, `info`, `debug`, or `trace`.
    pub level: String,
    /// The module that logged it, for example `wirewolf_probe::measure`.
    pub target: String,
    pub message: String,
}

/// `GET /api/v1/session`: who is signed in and what they may do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    /// Sign-in methods this server offers: `oidc`, `header`. Empty when auth isn't configured.
    pub methods: Vec<String>,
    pub user: Option<SessionUser>,
    /// Whether this visitor may run speed tests, switch demo scenarios, and save settings.
    pub can_write: bool,
    /// Whether the dashboard and read API need a signed-in user.
    pub reads_require_login: bool,
    /// Send as `X-Wirewolf-CSRF` on writes when signed in with OIDC.
    pub csrf: Option<String>,
    /// Where to send the browser to sign in (`/auth/login`), when OIDC is on.
    pub login_url: Option<String>,
    /// `POST` here (with the CSRF header) to sign out, when signed in with OIDC.
    pub logout_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionUser {
    /// Stable id: the OIDC subject or the proxy's user header.
    pub id: String,
    pub name: Option<String>,
    pub email: Option<String>,
    /// `oidc` or `header`.
    pub via: String,
}
