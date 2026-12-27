//! A scripted driver that publishes realistic data into a [`Hub`] without touching the network.
//!
//! Used by `wirewolf serve --demo`, by UI development, and by screenshots. Each scenario shapes
//! the live path; 24 hours of history (samples, speed runs, and a few past incidents) is
//! backfilled at startup so every view has something to show.

use std::time::Duration;

use jiff::{Timestamp, ToSpan};

use crate::diagnose::{diagnose, with_targets};
use crate::hub::{Command, Hub};
use crate::model::*;

/// Live update interval.
pub const TICK: Duration = Duration::from_secs(2);

/// Time between updates of a running speed test.
pub const SPEED_STEP: Duration = Duration::from_millis(500);

pub fn scenarios() -> Vec<Scenario> {
    let s = |id: &str, name: &str, description: &str| Scenario {
        id: id.into(),
        name: name.into(),
        description: description.into(),
    };
    vec![
        s("healthy", "Healthy", "Fiber connection, everything passing."),
        s("wifi_loss", "Wi-Fi loss", "The local link drops 8–15% of packets."),
        s("wifi_jitter", "Wi-Fi jitter", "No loss and a steady median, but 1 ping in 20 takes 40–200 ms."),
        s("isp_outage", "ISP outage", "The router answers but the provider's network is down."),
        s("dns_down", "DNS down", "The internet answers by IP but the resolver times out."),
        s("ipv6_broken", "IPv6 broken", "IPv4 works, but IPv6 connections time out."),
        s("captive_portal", "Captive portal", "HTTP is intercepted by a login page."),
        s("bufferbloat", "Bufferbloat", "Latency spikes under load; speed tests grade poorly."),
        s("slow_link", "Slow link", "The host's Ethernet port negotiated 100 Mbps instead of gigabit."),
        s("flapping", "Flapping", "Alternates between healthy and an ISP outage every 40s."),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Healthy,
    WifiLoss,
    WifiJitter,
    IspOutage,
    DnsDown,
    Ipv6Broken,
    CaptivePortal,
    Bufferbloat,
    SlowLink,
}

fn kind_at(scenario: &str, elapsed: Duration) -> Kind {
    match scenario {
        "wifi_loss" => Kind::WifiLoss,
        "wifi_jitter" => Kind::WifiJitter,
        "isp_outage" => Kind::IspOutage,
        "dns_down" => Kind::DnsDown,
        "ipv6_broken" => Kind::Ipv6Broken,
        "captive_portal" => Kind::CaptivePortal,
        "bufferbloat" => Kind::Bufferbloat,
        "slow_link" => Kind::SlowLink,
        "flapping" if (elapsed.as_secs() / 40) % 2 == 1 => Kind::IspOutage,
        _ => Kind::Healthy,
    }
}

pub fn meta(scenario: &str) -> Meta {
    Meta {
        version: env!("CARGO_PKG_VERSION").into(),
        api_version: API_VERSION.into(),
        mode: "demo".into(),
        host: "wirewolf-demo".into(),
        scenarios: scenarios(),
        scenario: Some(scenario.into()),
        // The demo backfills 24 hours of history.
        monitoring_since: Some(jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24)),
        instance: None,
    }
}

/// Backfills history, then publishes live data until the task is dropped.
pub async fn run(hub: Hub, scenario: String) {
    let mut commands = hub.take_commands().expect("demo driver needs the command receiver");
    let mut demo = Demo::new(hub, &scenario, Timestamp::now());
    let mut ticker = tokio::time::interval(TICK);
    let mut speed = tokio::time::interval(SPEED_STEP);
    // Idle between speed tests, so don't catch up on the ticks that passed meanwhile.
    speed.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = ticker.tick() => demo.tick(Timestamp::now()),
            _ = speed.tick(), if !demo.speed.is_empty() => demo.step_speed(),
            Some(command) = commands.recv() => match command {
                Command::SetScenario(id) => { demo.set_scenario(&id, Timestamp::now()); }
                Command::RunSpeedTest(_) => { demo.run_speed(Timestamp::now()); }
                Command::ApplyConfig(_) | Command::TestNotification(_) => {}
            }
        }
    }
}

fn publish(hub: &Hub, at: Timestamp, kind: Kind) {
    let hops = hops(kind);
    for hop in &hops {
        hub.push_sample(sample(at, hop));
    }
    let targets = targets(kind);
    for t in &targets {
        hub.push_sample(target_sample(at, t));
    }
    let verdict = with_targets(diagnose(&hops), &targets);
    hub.publish_snapshot(Snapshot { at, verdict, hops, open_incident: None, targets });
}

/// The snapshot a scenario shows at its start, without publishing it. For tests and examples.
pub fn snapshot(scenario: &str, at: Timestamp) -> Snapshot {
    let kind = kind_at(scenario, Duration::ZERO);
    let (hops, targets) = (hops(kind), targets(kind));
    let verdict = with_targets(diagnose(&hops), &targets);
    Snapshot { at, verdict, hops, open_incident: None, targets }
}

/// The demo's config: the defaults plus a few user targets, as if from a file.
pub fn config() -> crate::config::Loaded {
    use crate::config::{Config, Loaded, Source, UserTarget};
    let t = |name: &str, check: &str, critical: bool| UserTarget { name: name.into(), check: check.into(), critical, verify_tls: true };
    let config = Config {
        targets: vec![
            t("NAS", "tcp://nas.local:445", true),
            UserTarget { verify_tls: false, ..t("Router admin", "https://router.local", false) },
            t("Printer", "ping://10.0.0.5", false),
            t("Pi-hole", "dns://pihole.local", false),
        ],
        // A gigabit plan, which the demo's healthy speed tests (about 900 Mbps) roughly meet.
        speed: crate::config::Speed { plan_down_mbps: 1000.0, plan_up_mbps: 1000.0, ..Default::default() },
        ..Config::default()
    };
    let sources = [
        ("targets".to_string(), Source::File),
        ("speed.plan_down_mbps".to_string(), Source::File),
        ("speed.plan_up_mbps".to_string(), Source::File),
    ]
    .into();
    Loaded { config, path: Some("wirewolf.toml (demo)".into()), sources }
}

fn targets(kind: Kind) -> Vec<Target> {
    let lossy = kind == Kind::WifiLoss;
    let t = |id: &str, name: &str, check: &str, kind: &str, critical: bool, base: f64| {
        let loss = if lossy { [0.0, 0.0, 20.0, 40.0][fastrand::usize(..4)] } else { 0.0 };
        let rtt = round1(jitter(if lossy { base * 4.0 } else { base }, base / 3.0));
        let status = if loss >= 10.0 { Status::Warn } else { Status::Pass };
        let detail = match kind {
            "tcp" => format!("TCP :445 in {rtt:.1} ms"),
            "https" => format!("200 OK in {rtt:.0} ms"),
            "ping" if loss > 0.0 => format!("{rtt:.1} ms, {loss:.0}% loss"),
            "ping" => format!("{rtt:.1} ms, no loss"),
            _ => format!("one.one.one.one → 1.1.1.1 in {rtt:.1} ms"),
        };
        Target {
            id: id.into(),
            name: name.into(),
            check: check.into(),
            kind: kind.into(),
            critical,
            status,
            detail,
            rtt_ms: Some(rtt),
            loss_pct: Some(loss),
        }
    };
    vec![
        t("target:nas", "NAS", "tcp://nas.local:445", "tcp", true, 1.6),
        t("target:router-admin", "Router admin", "https://router.local", "https", false, 9.0),
        t("target:printer", "Printer", "ping://10.0.0.5", "ping", false, 4.0),
        t("target:pi-hole", "Pi-hole", "dns://pihole.local", "dns", false, 2.2),
    ]
}

fn target_sample(at: Timestamp, t: &Target) -> Sample {
    Sample { at, hop: t.id.clone(), status: t.status, rtt_ms: t.rtt_ms, jitter_ms: None, loss_pct: t.loss_pct, spread: Spread::default(), span_s: None }
}

fn sample(at: Timestamp, hop: &Hop) -> Sample {
    Sample::of(at, &hop.id, hop.status, &hop.metrics)
}

/// A burst's spread around its median: `tail` is how far the slowest pings stray.
fn burst(median: f64, tail: f64, sent: u16) -> Spread {
    let p95 = median + tail * (0.4 + fastrand::f64() * 0.6);
    Spread {
        rtt_min_ms: Some(round1(median * (0.6 + fastrand::f64() * 0.2))),
        rtt_p95_ms: Some(round1(p95)),
        rtt_max_ms: Some(round1(p95 + tail * fastrand::f64() * 1.2)),
        sent: Some(sent),
        ..Spread::default()
    }
}

fn jitter(base: f64, spread: f64) -> f64 {
    (base + (fastrand::f64() - 0.5) * 2.0 * spread).max(0.1)
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn ev(key: &str, value: impl ToString) -> Evidence {
    Evidence { key: key.into(), value: value.to_string() }
}

fn check(name: &str, status: Status, detail: impl Into<String>, rtt_ms: Option<f64>) -> Check {
    Check { name: name.into(), status, detail: detail.into(), rtt_ms }
}

fn summary(m: &HopMetrics) -> String {
    match (m.rtt_ms, m.loss_pct) {
        (Some(rtt), Some(loss)) if loss >= 0.5 => format!("{rtt:.1} ms, {loss:.0}% loss"),
        (Some(rtt), _) => format!("{rtt:.1} ms, no loss"),
        (None, Some(loss)) => format!("{loss:.0}% loss"),
        (None, None) => "no response".into(),
    }
}

/// Builds the path for a scenario, with noise.
fn hops(kind: Kind) -> Vec<Hop> {
    let bloat = kind == Kind::Bufferbloat;
    let wifi_loss = if kind == Kind::WifiLoss { round1(jitter(11.5, 3.5)) } else { 0.0 };
    // A busy channel delays a few pings a lot and the rest not at all.
    let wifi_tail = match kind {
        Kind::WifiJitter => jitter(70.0, 30.0),
        Kind::WifiLoss => jitter(12.0, 6.0),
        _ => jitter(1.5, 0.8),
    };

    // Host: a four-port machine with one cable plugged in.
    let slow = kind == Kind::SlowLink;
    let port = |name: &str, link: bool| Interface {
        name: name.into(),
        via: None,
        default_route: false,
        link,
        wireless: false,
        speed_mbps: link.then_some(if slow { 100 } else { 1000 }),
        duplex: link.then(|| "full".into()),
        addresses: vec![],
        rx_errors: Some(0),
        tx_errors: Some(0),
        rx_dropped: Some(if link { 112 } else { 0 }),
        tx_dropped: Some(0),
        carrier_changes: Some(if link { 2 } else { 0 }),
    };
    let mut checks = vec![
        check("Interface up", Status::Pass, if slow { "eth0, 100 Mbps" } else { "eth0, 1 Gbps" }, None),
        check("IPv4 address", Status::Pass, "192.168.1.42/24 via DHCP", None),
        check("IPv6 address", Status::Pass, "2001:db8:4f2a::42/64", None),
    ];
    if slow {
        checks.push(check("eth0 speed", Status::Warn, "eth0 linked at 100 Mbps", None));
    }
    let host = Hop {
        id: "host".into(),
        kind: HopKind::Host,
        label: "This host".into(),
        target: Some("eth0 · 192.168.1.42/24".into()),
        status: if slow { Status::Warn } else { Status::Pass },
        summary: if slow { "eth0 linked at 100 Mbps".into() } else { "eth0 up, 192.168.1.42".into() },
        metrics: HopMetrics::default(),
        evidence: vec![
            ev("interface", "eth0"),
            ev("ipv4", "192.168.1.42/24"),
            ev("ipv6", "2001:db8:4f2a::42/64"),
            ev("mtu", 1500),
            ev("public ip", "203.0.113.77"),
            ev("cgnat", "no"),
        ],
        checks,
        interfaces: vec![
            Interface { default_route: true, addresses: vec!["192.168.1.42/24".into(), "2001:db8:4f2a::42/64".into()], ..port("eth0", true) },
            port("eth1", false),
            port("eth2", false),
            port("eth3", false),
        ],
        notes: vec![],
    };

    // Gateway
    let gw_rtt = round1(jitter(if wifi_loss > 0.0 { 6.0 } else { 1.4 }, if wifi_loss > 0.0 { 3.0 } else { 0.4 }));
    let gw_metrics = HopMetrics {
        rtt_ms: Some(gw_rtt),
        jitter_ms: Some(round1(jitter(if wifi_loss > 0.0 { 4.0 } else { 0.2 }, 0.1) + wifi_tail / 10.0)),
        loss_pct: Some(wifi_loss),
        spread: burst(gw_rtt, wifi_tail, 20),
    };
    let gateway = Hop {
        id: "gateway".into(),
        kind: HopKind::Gateway,
        label: "Gateway".into(),
        target: Some("192.168.1.1".into()),
        status: if wifi_loss >= 2.0 { Status::Warn } else { Status::Pass },
        summary: summary(&gw_metrics),
        metrics: gw_metrics,
        evidence: vec![
            ev("address", "192.168.1.1"),
            ev("mac vendor", "Ubiquiti"),
            ev("method", "ICMP echo × 20"),
        ],
        checks: vec![check("ICMP echo", if wifi_loss >= 2.0 { Status::Warn } else { Status::Pass }, format!("20 sent, {:.0}% lost", wifi_loss), Some(gw_rtt))],
        interfaces: vec![],
        notes: vec![],
    };

    let isp_down = kind == Kind::IspOutage;

    // ISP edge
    let isp_metrics = if isp_down {
        HopMetrics { rtt_ms: None, jitter_ms: None, loss_pct: Some(100.0), spread: Spread { sent: Some(5), ..Spread::default() } }
    } else {
        let rtt = round1(gw_rtt + jitter(if bloat { 38.0 } else { 3.1 }, if bloat { 30.0 } else { 0.6 }));
        HopMetrics {
            rtt_ms: Some(rtt),
            jitter_ms: Some(round1(jitter(if bloat { 22.0 } else { 0.4 }, 0.2))),
            loss_pct: Some(wifi_loss),
            spread: burst(rtt, wifi_tail + if bloat { 60.0 } else { 1.0 }, 5),
        }
    };
    let isp = Hop {
        id: "isp".into(),
        kind: HopKind::Isp,
        label: "ISP".into(),
        target: Some("100.64.0.1 (AS64500 Example Fiber)".into()),
        status: if isp_down { Status::Fail } else if bloat { Status::Warn } else { Status::Pass },
        summary: summary(&isp_metrics),
        metrics: isp_metrics,
        evidence: if isp_down {
            vec![
                ev("method", "ICMP TTL sweep"),
                ev("hop 1", "192.168.1.1 · 1.2 ms"),
                ev("hop 2", "* * * (no reply)"),
                ev("hop 3", "* * * (no reply)"),
            ]
        } else {
            vec![ev("method", "ICMP TTL 2"), ev("asn", "AS64500 Example Fiber"), ev("pop", "SYD")]
        },
        checks: vec![check(
            "First ISP hop",
            if isp_down { Status::Fail } else { Status::Pass },
            if isp_down { "no reply from hop 2 within 4s" } else { "100.64.0.1 answers" },
            isp_metrics.rtt_ms,
        )],
        interfaces: vec![],
        notes: vec![],
    };

    // Internet
    let downstream_skip = isp_down;
    let v6_broken = kind == Kind::Ipv6Broken;
    let targets = [("Cloudflare", "1.1.1.1:443", 0.0), ("Google", "8.8.8.8:443", 1.3), ("Quad9", "9.9.9.9:443", 2.1)];
    let inet_base = isp.metrics.rtt_ms.unwrap_or(0.0) + 4.5;
    let inet_checks: Vec<Check> = targets
        .iter()
        .flat_map(|(name, addr, extra)| {
            let rtt = round1(jitter(inet_base + extra, if bloat { 25.0 } else { 0.8 }));
            let v6 = round1(rtt + 0.6);
            [
                if downstream_skip {
                    check(&format!("{name} v4"), Status::Skip, format!("{addr} — skipped, ISP down"), None)
                } else {
                    check(&format!("{name} v4"), Status::Pass, format!("TCP handshake to {addr}"), Some(rtt))
                },
                if downstream_skip {
                    check(&format!("{name} v6"), Status::Skip, "skipped, ISP down", None)
                } else if v6_broken {
                    check(&format!("{name} v6"), Status::Fail, "2001:db8::443 — connection timed out (5 tries)", None)
                } else {
                    check(&format!("{name} v6"), Status::Pass, "TCP handshake over IPv6", Some(v6))
                },
            ]
        })
        .collect();
    let inet_metrics = if downstream_skip {
        HopMetrics::default()
    } else {
        let best = inet_checks.iter().filter_map(|c| c.rtt_ms).fold(f64::MAX, f64::min);
        HopMetrics {
            rtt_ms: Some(best),
            jitter_ms: Some(round1(jitter(if bloat { 18.0 } else { 0.5 }, 0.3))),
            loss_pct: Some(if v6_broken { 50.0 } else { wifi_loss }),
            spread: burst(best, wifi_tail + if bloat { 50.0 } else { 1.5 }, 5),
        }
    };
    let internet = Hop {
        id: "internet".into(),
        kind: HopKind::Internet,
        label: "Internet".into(),
        target: Some("Cloudflare · Google · Quad9".into()),
        status: if downstream_skip { Status::Skip } else if bloat || v6_broken { Status::Warn } else { Status::Pass },
        summary: if downstream_skip {
            "skipped — ISP is down".into()
        } else if v6_broken {
            format!("IPv6 broken, IPv4 works ({})", summary(&inet_metrics))
        } else {
            summary(&inet_metrics)
        },
        metrics: inet_metrics,
        evidence: vec![ev("method", "TCP :443 handshake × 5 per target"), ev("families", "IPv4 + IPv6")],
        checks: inet_checks,
        interfaces: vec![],
        notes: vec![],
    };

    // DNS
    let dns_down = kind == Kind::DnsDown;
    let dns_rtt = round1(jitter(if bloat { 45.0 } else { 11.0 }, 3.0));
    let dns_checks = if downstream_skip {
        vec![
            check("System resolver", Status::Skip, "192.168.1.1 — skipped", None),
            check("Cloudflare 1.1.1.1", Status::Skip, "skipped", None),
            check("Google 8.8.8.8", Status::Skip, "skipped", None),
        ]
    } else if dns_down {
        vec![
            check("System resolver", Status::Fail, "192.168.1.1 — timed out after 4s (3 tries)", None),
            check("Cloudflare 1.1.1.1", Status::Pass, "example.com → 93.184.215.14", Some(dns_rtt)),
            check("Google 8.8.8.8", Status::Pass, "example.com → 93.184.215.14", Some(round1(dns_rtt + 2.0))),
        ]
    } else {
        vec![
            check("System resolver", Status::Pass, "192.168.1.1 — example.com → 93.184.215.14", Some(round1(dns_rtt + 1.2))),
            check("Cloudflare 1.1.1.1", Status::Pass, "example.com → 93.184.215.14", Some(dns_rtt)),
            check("Google 8.8.8.8", Status::Pass, "example.com → 93.184.215.14", Some(round1(dns_rtt + 2.0))),
        ]
    };
    let dns_metrics = if downstream_skip || dns_down {
        HopMetrics { rtt_ms: None, jitter_ms: None, loss_pct: if dns_down { Some(100.0) } else { None }, spread: Spread::default() }
    } else {
        HopMetrics { rtt_ms: Some(round1(dns_rtt + 1.2)), jitter_ms: Some(round1(jitter(1.0, 0.5))), loss_pct: Some(0.0), spread: Spread::default() }
    };
    let dns = Hop {
        id: "dns".into(),
        kind: HopKind::Dns,
        label: "DNS".into(),
        target: Some("192.168.1.1".into()),
        status: if downstream_skip { Status::Skip } else if dns_down { Status::Fail } else if bloat { Status::Warn } else { Status::Pass },
        summary: if downstream_skip {
            "skipped — ISP is down".into()
        } else if dns_down {
            "system resolver timing out; public resolvers fine".into()
        } else {
            format!("{:.1} ms via system resolver", dns_rtt + 1.2)
        },
        metrics: dns_metrics,
        evidence: vec![ev("resolvers", "192.168.1.1 (from /etc/resolv.conf)"), ev("query", "example.com A/AAAA")],
        checks: dns_checks,
        interfaces: vec![],
        notes: vec![],
    };

    // Web
    let portal = kind == Kind::CaptivePortal;
    let web_skip = downstream_skip || dns_down;
    let web_rtt = round1(jitter(if bloat { 120.0 } else { 38.0 }, 8.0));
    let web = Hop {
        id: "web".into(),
        kind: HopKind::Web,
        label: "Web".into(),
        target: Some("cp.cloudflare.com".into()),
        status: if web_skip { Status::Skip } else if portal { Status::Fail } else { Status::Pass },
        summary: if web_skip {
            "skipped — no name resolution".into()
        } else if portal {
            "HTTP redirected to a login page".into()
        } else {
            format!("HTTPS in {web_rtt:.0} ms")
        },
        metrics: HopMetrics { rtt_ms: (!web_skip).then_some(web_rtt), jitter_ms: None, loss_pct: None, spread: Spread::default() },
        evidence: if portal {
            vec![ev("http status", "302 Found"), ev("location", "http://login.hotspot.example/?mac=…")]
        } else {
            vec![ev("http status", "204 No Content"), ev("tls", "TLS 1.3, cert valid 61 days")]
        },
        checks: vec![
            if web_skip {
                check("Captive portal", Status::Skip, "skipped", None)
            } else if portal {
                check("Captive portal", Status::Fail, "expected 204, got 302 → login.hotspot.example", Some(web_rtt))
            } else {
                check("Captive portal", Status::Pass, "204 from cp.cloudflare.com", Some(web_rtt))
            },
            if web_skip || portal {
                check("TLS handshake", Status::Skip, "skipped", None)
            } else {
                check("TLS handshake", Status::Pass, "TLS 1.3 to www.cloudflare.com", Some(round1(web_rtt * 0.7)))
            },
        ],
        interfaces: vec![],
        notes: vec![],
    };

    vec![host, gateway, isp, internet, dns, web]
}

fn speed_result(kind: Kind, id: String, started: Timestamp) -> SpeedRun {
    let bloat = kind == Kind::Bufferbloat;
    let idle = round1(jitter(9.0, 1.0));
    let loaded = round1(idle + if bloat { jitter(240.0, 60.0) } else { jitter(6.0, 3.0) });
    let slow = kind == Kind::SlowLink;
    let down = round1(jitter(if slow { 93.0 } else if bloat { 310.0 } else { 920.0 }, if slow { 2.0 } else { 30.0 }));
    let up = round1(jitter(if slow { 91.0 } else if bloat { 45.0 } else { 880.0 }, if slow { 2.0 } else { 25.0 }));
    SpeedRun {
        id,
        started,
        state: SpeedState::Complete,
        backend: "demo".into(),
        server: Some("Cloudflare SYD".into()),
        down_mbps: Some(down),
        up_mbps: Some(up),
        idle_latency_ms: Some(idle),
        loaded_latency_ms: Some(loaded),
        bloat: Some(BloatGrade::from_increase_ms(loaded - idle)),
        // About 4s of transfer in each direction.
        bytes_used: Some(((down + up) * 1_000_000.0 / 8.0 * 4.0) as u64),
        progress: Some(1.0),
        error: None,
    }
}

/// Every update of one scripted speed test, [`SPEED_STEP`] apart, ending with its result.
fn speed_frames(kind: Kind, started: Timestamp) -> Vec<SpeedRun> {
    let id = format!("speed-{}", started.as_millisecond());
    let finished = speed_result(kind, id, started);
    if kind == Kind::IspOutage {
        return vec![SpeedRun {
            state: SpeedState::Failed,
            down_mbps: None,
            up_mbps: None,
            idle_latency_ms: None,
            loaded_latency_ms: None,
            bloat: None,
            bytes_used: Some(0),
            progress: None,
            error: Some("could not reach speed.cloudflare.com".into()),
            ..finished
        }];
    }
    // 10s: latency, then download ramp, then upload ramp.
    let mut frames: Vec<_> = (0..=20u32)
        .map(|step| {
            let progress = f64::from(step) / 20.0;
            let down_phase = ((progress - 0.1) / 0.45).clamp(0.0, 1.0);
            let up_phase = ((progress - 0.55) / 0.45).clamp(0.0, 1.0);
            SpeedRun {
                state: SpeedState::Running,
                down_mbps: (down_phase > 0.0).then(|| round1(finished.down_mbps.unwrap() * down_phase.sqrt())),
                up_mbps: (up_phase > 0.0).then(|| round1(finished.up_mbps.unwrap() * up_phase.sqrt())),
                loaded_latency_ms: (down_phase > 0.0).then_some(finished.loaded_latency_ms.unwrap()),
                bloat: None,
                bytes_used: Some((finished.bytes_used.unwrap() as f64 * progress) as u64),
                progress: Some(progress),
                ..finished.clone()
            }
        })
        .collect();
    frames.push(finished);
    frames
}

/// The demo without a clock or an async runtime, so it also runs in a browser as WebAssembly
/// (`crates/wirewolf-demo`). The caller calls [`Demo::tick`] every [`TICK`] and, while a speed test runs, [`Demo::step_speed`] every
/// [`SPEED_STEP`].
#[derive(Debug)]
pub struct Demo {
    hub: Hub,
    scenario: String,
    started: Timestamp,
    speed: std::collections::VecDeque<SpeedRun>,
}

impl Demo {
    /// Backfills history up to `now` and publishes the first snapshot.
    pub fn new(hub: Hub, scenario: &str, now: Timestamp) -> Self {
        hub.set_config(config().view());
        backfill(&hub, now);
        let demo = Self { hub, scenario: scenario.into(), started: now, speed: Default::default() };
        demo.tick(now);
        demo
    }

    fn kind(&self, now: Timestamp) -> Kind {
        kind_at(&self.scenario, now.duration_since(self.started).try_into().unwrap_or_default())
    }

    /// Publishes one probe cycle.
    pub fn tick(&self, now: Timestamp) {
        publish(&self.hub, now, self.kind(now));
    }

    /// Switches scenario, or returns false if there's none with this ID.
    pub fn set_scenario(&mut self, id: &str, now: Timestamp) -> bool {
        if !scenarios().iter().any(|s| s.id == id) {
            return false;
        }
        self.scenario = id.into();
        self.started = now;
        self.hub.update_meta(|m| m.scenario = Some(id.into()));
        self.tick(now);
        true
    }

    /// Starts a speed test, or returns false if one is running.
    pub fn run_speed(&mut self, now: Timestamp) -> bool {
        if self.hub.speed_running() {
            return false;
        }
        self.speed = speed_frames(self.kind(now), now).into();
        self.step_speed();
        true
    }

    /// Publishes the next speed test update, if there is one.
    pub fn step_speed(&mut self) {
        if let Some(run) = self.speed.pop_front() {
            self.hub.upsert_speed(run);
        }
    }
}

/// Fills 24 hours of history ending at `now`: one sample per hop per minute, hourly speed runs,
/// and six past incidents.
fn backfill(hub: &Hub, now: Timestamp) {
    let start = now - 24.hours();
    // (start minute offset, duration minutes, kind)
    let episodes = [
        (2 * 60 + 30, 40, Kind::Ipv6Broken),
        (4 * 60 + 12, 25, Kind::WifiLoss),
        (9 * 60 + 15, 12, Kind::Ipv6Broken),
        (15 * 60 + 40, 6, Kind::IspOutage),
        (17 * 60 + 20, 4, Kind::DnsDown),
        (21 * 60 + 5, 3, Kind::DnsDown),
    ];
    let kind_at_minute = |m: i64| {
        episodes
            .iter()
            .find(|(s, d, _)| m >= *s && m < s + d)
            .map(|(_, _, k)| *k)
            // A congested evening: bufferbloat from 19:00 to 21:00 relative to start.
            .unwrap_or(if (19 * 60..21 * 60).contains(&m) { Kind::Bufferbloat } else { Kind::Healthy })
    };

    let mut samples = Vec::new();
    let mut incidents = Vec::new();
    let mut open: Option<Incident> = None;
    for minute in 0..24 * 60 {
        let at = start + minute.minutes();
        let kind = kind_at_minute(minute);
        let hops = hops(kind);
        samples.extend(hops.iter().map(|h| sample(at, h)));
        samples.extend(targets(kind).iter().map(|t| target_sample(at, t)));
        let verdict = diagnose(&hops);
        let bad = matches!(verdict.severity, Severity::Down | Severity::Degraded) && kind != Kind::Bufferbloat;
        match (open.take(), bad) {
            (None, true) => {
                let id = format!("inc-past-{}", incidents.len() + 1);
                open = Some(Incident {
                    id: id.clone(),
                    started: at,
                    ended: None,
                    severity: verdict.severity,
                    headline: verdict.headline.clone(),
                    blame: verdict.blame.clone(),
                    pattern: verdict.pattern,
                    evidence: Snapshot { at, verdict, hops, open_incident: Some(id), targets: targets(kind) },
                });
            }
            (Some(incident), true) => open = Some(incident),
            (Some(mut incident), false) => {
                incident.ended = Some(at);
                incidents.push(incident);
            }
            (None, false) => {}
        }
    }
    incidents.extend(open);

    let speed = (0..24)
        .map(|h| {
            let at = start + (h * 60 + 30).minutes();
            speed_result(kind_at_minute(h * 60 + 30), format!("speed-past-{h}"), at)
        })
        .collect();

    hub.load_history(samples, speed, incidents);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SpeedState;

    fn demo(scenario: &str) -> (Hub, Demo, Timestamp) {
        let (hub, now) = (Hub::new(meta(scenario)), Timestamp::now());
        (hub.clone(), Demo::new(hub, scenario, now), now)
    }

    #[test]
    fn starts_with_a_snapshot_and_a_day_of_history() {
        let (hub, _, _) = demo("isp_outage");
        assert_eq!(hub.snapshot().unwrap().verdict.blame.as_deref(), Some("isp"));
        assert!(hub.incidents().iter().any(|i| i.id == "inc-past-6"));
        assert_eq!(hub.speed_runs().len(), 24);
    }

    #[test]
    fn switches_scenario_and_ignores_unknown_ones() {
        let (hub, mut demo, now) = demo("healthy");
        assert!(demo.set_scenario("dns_down", now));
        assert!(!demo.set_scenario("nope", now));
        assert_eq!(hub.meta().scenario.as_deref(), Some("dns_down"));
        assert_eq!(hub.snapshot().unwrap().verdict.blame.as_deref(), Some("dns"));
    }

    #[test]
    fn steps_one_speed_test_at_a_time_to_its_result() {
        let (hub, mut demo, now) = demo("healthy");
        assert!(demo.run_speed(now));
        assert!(!demo.run_speed(now));
        while hub.speed_running() {
            demo.step_speed();
        }
        assert_eq!(hub.speed_runs().iter().filter(|r| r.state == SpeedState::Complete).count(), 25);
        assert!(demo.run_speed(now + 1.second()));
    }
}
