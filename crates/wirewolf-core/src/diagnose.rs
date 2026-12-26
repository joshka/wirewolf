//! Turns a path of hops into one verdict.
//!
//! The rule, borrowed from wtfi2: blame the *first* break on the path and treat everything
//! downstream as collateral. With no hard break, blame the first degraded hop. A few patterns get
//! a more specific explanation (DNS failing while the internet answers by IP, HTTP intercepted
//! while DNS and TCP work).

use crate::config::Thresholds;
use crate::explain::{explain, explain_target};
use crate::lookups::SlowLookups;
use crate::model::{Confidence, Hop, HopKind, Pattern, Severity, Status, Target, Verdict};

/// Diagnoses a path with the default limits. `hops` must be in path order.
pub fn diagnose(hops: &[Hop]) -> Verdict {
    diagnose_with(hops, &Thresholds::default())
}

/// Diagnoses a path and explains it against the configured limits. `hops` must be in path order.
pub fn diagnose_with(hops: &[Hop], limits: &Thresholds) -> Verdict {
    let mut verdict = conclude(hops);
    verdict.pattern = pattern(&verdict, hops);
    explain(&mut verdict, hops, limits);
    verdict
}

fn conclude(hops: &[Hop]) -> Verdict {
    let probes = hops.iter().map(|h| h.checks.len().max(1)).sum::<usize>();
    let method = format!("{probes} checks across {} hops", hops.len());

    if hops.iter().all(|h| matches!(h.status, Status::Pending | Status::NotApplicable)) {
        return Verdict {
            severity: Severity::Unknown,
            headline: "Waiting for the first measurements".into(),
            detail: "No probes have completed yet.".into(),
            blame: None,
            confidence: Confidence::Low,
            fix_hint: None,
            method,
            bottom_line: None,
            confidence_reason: None,
            steps: vec![],
            held_cycles: None,
            pattern: None,
        };
    }

    let status_of = |kind: HopKind| hops.iter().find(|h| h.kind == kind).map(|h| h.status);

    if let Some(hop) = hops.iter().find(|h| h.status == Status::Fail) {
        let (headline, detail, fix_hint) = explain_failure(hop, &status_of);
        return Verdict {
            severity: Severity::Down,
            headline,
            detail,
            blame: Some(hop.id.clone()),
            // A hop that was only inferred (the ISP edge without a raw socket) can't carry
            // more than low confidence: the break could be there or anywhere further out.
            confidence: if inferred(hop) {
                Confidence::Low
            } else if hop.checks.len() >= 2 {
                Confidence::High
            } else {
                Confidence::Medium
            },
            fix_hint,
            method,
            bottom_line: None,
            confidence_reason: None,
            steps: vec![],
            held_cycles: None,
            pattern: None,
        };
    }

    if let Some(hop) = hops.iter().find(|h| h.status == Status::Warn) {
        let (headline, detail, fix_hint) = explain_degraded(hop);
        return Verdict {
            severity: Severity::Degraded,
            headline,
            detail,
            blame: Some(hop.id.clone()),
            confidence: SlowLookups::of(hop).map_or(Confidence::Medium, |s| s.confidence()),
            fix_hint,
            method,
            bottom_line: None,
            confidence_reason: None,
            steps: vec![],
            held_cycles: None,
            pattern: None,
        };
    }

    Verdict {
        severity: Severity::Healthy,
        headline: "Everything looks good".into(),
        detail: "The gateway, internet, DNS, and web checks all pass.".into(),
        blame: None,
        confidence: Confidence::High,
        fix_hint: None,
        method,
        bottom_line: None,
        confidence_reason: None,
        steps: vec![],
        held_cycles: None,
        pattern: None,
    }
}

type Explanation = (String, String, Option<String>);

/// The kind of problem the verdict describes, from the blamed hop and how it went wrong.
fn pattern(verdict: &Verdict, hops: &[Hop]) -> Option<Pattern> {
    let hop = hops.iter().find(|h| Some(&h.id) == verdict.blame.as_ref())?;
    let down = verdict.severity == Severity::Down;
    Some(match hop.kind {
        HopKind::Host if down => return None,
        HopKind::Host => {
            if explain_port(hop).is_some() {
                Pattern::PortLink
            } else {
                Pattern::WifiLocal
            }
        }
        HopKind::Gateway => Pattern::WifiLocal,
        HopKind::Isp if down => Pattern::IspDown,
        HopKind::Isp => Pattern::Congestion,
        HopKind::Internet if down => Pattern::InternetDown,
        HopKind::Internet => match broken_family(hop) {
            Some("IPv6") => Pattern::Ipv6Broken,
            Some(_) => Pattern::Ipv4Broken,
            None => Pattern::Congestion,
        },
        // Slow through every resolver isn't a DNS server's fault, so it isn't "DNS only".
        HopKind::Dns if SlowLookups::of(hop).is_some_and(|s| !s.blames_resolver()) => return None,
        HopKind::Dns => Pattern::DnsOnly,
        HopKind::Web if down => Pattern::Portal,
        HopKind::Web => return None,
    })
}

/// The address family that fails while the other works, from the internet hop's summary,
/// which the live assess step words "IPv6 broken, IPv4 works (…)" or the reverse.
pub fn broken_family(hop: &Hop) -> Option<&'static str> {
    if hop.summary.starts_with("IPv6 broken") {
        Some("IPv6")
    } else if hop.summary.starts_with("IPv4 broken") {
        Some("IPv4")
    } else {
        None
    }
}

/// The hop's status was derived from other hops rather than measured (the ISP edge when TTL
/// probes aren't possible).
pub fn inferred(hop: &Hop) -> bool {
    hop.summary.starts_with("inferred") || hop.evidence.iter().any(|e| e.key == "method" && e.value.starts_with("inferred"))
}

fn explain_failure(hop: &Hop, status_of: &dyn Fn(HopKind) -> Option<Status>) -> Explanation {
    let s = |x: &str| x.to_string();
    match hop.kind {
        HopKind::Host => (
            s("This machine has no working network connection"),
            s("The network interface is down or has no usable address."),
            Some(s("Check the cable or Wi-Fi association, then DHCP.")),
        ),
        HopKind::Gateway => (
            s("Can't reach the router"),
            s("The default gateway isn't answering, so nothing beyond it can be reached."),
            Some(s("Check the router is powered on and the local link (cable or Wi-Fi) is up.")),
        ),
        HopKind::Isp => (
            s("Your internet provider's connection is down"),
            s("The router answers, but traffic dies just beyond it on the provider's side."),
            Some(s("Check the modem/ONT lights and your ISP's status page.")),
        ),
        HopKind::Internet => (
            s("The internet is unreachable"),
            s("The router answers, but no internet hosts accept connections."),
            Some(s("Restart the modem/router; if it persists, contact your ISP.")),
        ),
        HopKind::Dns if status_of(HopKind::Internet) == Some(Status::Pass) => (
            s("DNS is failing — the internet is reachable by IP"),
            s("Hosts answer by IP address, but names don't resolve. Websites will look down."),
            Some(s("Restart the router. If it keeps happening, set the router's DNS to 1.1.1.1. If the router just passes lookups on to your provider, their DNS is the cause.")),
        ),
        HopKind::Dns => (
            s("DNS is failing"),
            s("Names don't resolve."),
            Some(s("Check the configured resolver.")),
        ),
        HopKind::Web => (
            s("Web traffic is being intercepted"),
            s("DNS and connections work, but HTTP responses are not what was expected. This is \
               usually a captive portal or a filtering proxy."),
            Some(s("Open a browser to complete any login page, or check proxy settings.")),
        ),
    }
}

/// A warning about one of the host's ports, from its check name (`eth0 speed`, `eth0 errors`, …).
fn explain_port(hop: &Hop) -> Option<Explanation> {
    let check = hop.checks.iter().find(|c| c.status == Status::Warn)?;
    let (detail, hint) = match check.name.rsplit(' ').next()? {
        "speed" => (
            "The port negotiated below gigabit, which caps every transfer from this host.",
            "Check the cable: a damaged or old cable (or one with a broken pair) drops to 100 Mbps. Try another cable and switch port.",
        ),
        "duplex" => (
            "Half duplex means collisions and slow, lossy transfers. It usually comes from a failed autonegotiation.",
            "Set both ends to autonegotiate, then replace the cable if it persists.",
        ),
        "errors" => (
            "The port is receiving or sending corrupted frames, which get retransmitted or lost.",
            "Replace the cable or try another switch port; a bad patch lead is the usual cause.",
        ),
        "flapping" => (
            "The link went down and came back, interrupting everything on this host for a moment each time.",
            "Reseat or replace the cable, check the switch port, and turn off Energy-Efficient Ethernet if the switch offers it.",
        ),
        "subnet" => (
            "Two connected ports have addresses on the same network, so replies can leave by the wrong port.",
            "Bond the ports, or unplug or disable the one you don't use.",
        ),
        _ => return None,
    };
    Some((check.detail.clone(), detail.into(), Some(hint.into())))
}

/// One address family failing while the other works.
fn explain_family(hop: &Hop) -> Option<Explanation> {
    let broken = broken_family(hop)?;
    let works = if broken == "IPv6" { "IPv4" } else { "IPv6" };
    Some((
        format!("{broken} is broken; {works} still works"),
        format!(
            "Internet hosts answer over {works} but not over {broken}. Sites that prefer {broken} will load slowly or not at all until a connection falls back to {works}."
        ),
        Some(if broken == "IPv6" {
            "Check the router's IPv6 settings and your provider's IPv6 status. Turning off IPv6 on the router hides the problem until it's fixed.".into()
        } else {
            "Check the router's WAN settings and your provider's status page; IPv4 is what most of the internet still needs.".into()
        }),
    ))
}

fn explain_degraded(hop: &Hop) -> Explanation {
    let s = |x: &str| x.to_string();
    if let Some(e) = (hop.kind == HopKind::Host).then(|| explain_port(hop)).flatten() {
        return e;
    }
    if let Some(e) = (hop.kind == HopKind::Internet).then(|| explain_family(hop)).flatten() {
        return e;
    }
    if let Some(slow) = SlowLookups::of(hop) {
        return (s("Slow in name lookups"), slow.detail(), Some(slow.fix_hint()));
    }
    let loss = hop.metrics.loss_pct.unwrap_or(0.0);
    let lossy = loss >= 1.0;
    let side = match hop.kind {
        HopKind::Host | HopKind::Gateway => "on your local network (Wi-Fi or LAN)",
        HopKind::Isp => "at your internet provider",
        // The internet hop is the anycast targets, so slowness there isn't pinned on the ISP.
        HopKind::Internet => "reaching the internet",
        HopKind::Dns => "in name lookups",
        HopKind::Web => "in web requests",
    };
    if lossy {
        (
            format!("Packet loss {side}"),
            format!("{} is dropping {loss:.0}% of packets; everything after it inherits that.", hop.label),
            Some(match hop.kind {
                HopKind::Host | HopKind::Gateway => s("Check Wi-Fi signal or interference, or try a cable."),
                _ => s("If it persists, report the loss to your ISP with the incident report."),
            }),
        )
    } else {
        (
            format!("Slow {side}"),
            format!("{} is responding slowly ({}).", hop.label, hop.summary),
            Some(match hop.kind {
                HopKind::Host | HopKind::Gateway => s("Check Wi-Fi signal and whether a big upload, download, or backup is saturating the network."),
                HopKind::Isp | HopKind::Internet => s("Check nothing on your network is using the whole connection, then run a speed test."),
                HopKind::Dns => s("Compare against another resolver (for example 1.1.1.1); switch if it's faster."),
                HopKind::Web => s("If every site is slow, run a speed test; if only some are, it's those sites."),
            }),
        )
    }
}

/// What a target's detail says when macOS keeps wirewolf off the local network. The target itself
/// may be fine, so the verdict mustn't blame it.
pub const LOCAL_NETWORK_BLOCKED: &str = "macOS is blocking access to the local network";

/// Whether a target failed only because of [`LOCAL_NETWORK_BLOCKED`].
pub(crate) fn blocked(target: &Target) -> bool {
    target.status == Status::Fail && target.detail.contains(LOCAL_NETWORK_BLOCKED)
}

/// Folds user targets into a verdict. A failing `critical` target degrades an otherwise healthy
/// verdict and is blamed by its id. A broken path stays the headline, since it explains the
/// target too.
pub fn with_targets(verdict: Verdict, targets: &[Target]) -> Verdict {
    if verdict.severity != Severity::Healthy {
        return verdict;
    }
    let bad = targets.iter().filter(|t| t.critical && matches!(t.status, Status::Fail | Status::Warn));
    let Some(target) = bad.clone().find(|t| t.status == Status::Fail).or_else(|| bad.clone().next()) else {
        return verdict;
    };
    let others = bad.count() - 1;
    let more = match others {
        0 => String::new(),
        1 => " (and 1 more target)".into(),
        n => format!(" (and {n} more targets)"),
    };
    let failed = target.status == Status::Fail;
    let mut verdict = Verdict {
        severity: Severity::Degraded,
        headline: if failed { format!("{} is unreachable{more}", target.name) } else { format!("{} is slow{more}", target.name) },
        detail: format!("The path to the internet is fine, but {} ({}) {}: {}.", target.name, target.check, if failed { "fails" } else { "is degraded" }, target.detail),
        blame: Some(target.id.clone()),
        confidence: Confidence::Medium,
        fix_hint: Some(format!("Check {} itself: power, network cable, or the service on it.", target.name)),
        method: format!("{}, plus {} targets", verdict.method, targets.len()),
        bottom_line: None,
        confidence_reason: None,
        steps: verdict.steps,
        held_cycles: None,
        pattern: None,
    };
    if blocked(target) {
        verdict.headline = format!("macOS is blocking access to {}{more}", target.name);
        verdict.detail = format!("The path to the internet is fine, but macOS won't let wirewolf connect to devices on your local network, so it can't tell whether {} is working.", target.name);
        verdict.confidence = Confidence::High;
        verdict.fix_hint = Some("Open System Settings → Privacy & Security → Local Network and turn on the app wirewolf runs in.".into());
    }
    explain_target(&mut verdict, target);
    verdict
}

#[cfg(test)]
mod path_tests {
    use super::*;
    use crate::model::{Check, HopMetrics};

    fn hop(id: &str, kind: HopKind, status: Status) -> Hop {
        Hop {
            id: id.into(),
            kind,
            label: id.to_uppercase(),
            target: None,
            status,
            summary: "6.2 ms, no loss".into(),
            metrics: HopMetrics { rtt_ms: Some(6.2), jitter_ms: Some(0.3), loss_pct: Some(0.0), spread: Default::default() },
            evidence: vec![],
            checks: vec![],
            interfaces: vec![],
        }
    }

    /// The six hops in path order, all passing.
    fn path() -> Vec<Hop> {
        vec![
            hop("host", HopKind::Host, Status::Pass),
            hop("gateway", HopKind::Gateway, Status::Pass),
            hop("isp", HopKind::Isp, Status::Pass),
            hop("internet", HopKind::Internet, Status::Pass),
            hop("dns", HopKind::Dns, Status::Pass),
            hop("web", HopKind::Web, Status::Pass),
        ]
    }

    fn with(mut hops: Vec<Hop>, id: &str, f: impl FnOnce(&mut Hop)) -> Vec<Hop> {
        f(hops.iter_mut().find(|h| h.id == id).expect("hop"));
        hops
    }

    /// Everything after a hard failure is collateral, as the live assess step marks it.
    fn fail_at(id: &str) -> Vec<Hop> {
        let mut hops = path();
        let at = hops.iter().position(|h| h.id == id).unwrap();
        hops[at].status = Status::Fail;
        for h in &mut hops[at + 1..] {
            h.status = Status::Skip;
        }
        hops
    }

    #[test]
    fn nothing_measured_is_unknown() {
        let hops: Vec<Hop> = path().into_iter().map(|mut h| {
            h.status = Status::Pending;
            h
        }).collect();
        let v = diagnose(&hops);
        assert_eq!((v.severity, v.confidence), (Severity::Unknown, Confidence::Low));
        assert_eq!(v.blame, None);
        assert!(v.steps.is_empty(), "no steps until something was measured");
    }

    #[test]
    fn all_pass_is_healthy_with_high_confidence() {
        let v = diagnose(&path());
        assert_eq!((v.severity, v.confidence), (Severity::Healthy, Confidence::High));
        assert_eq!(v.blame, None);
        assert_eq!(v.method, "6 checks across 6 hops");
        assert_eq!(v.steps.len(), 6);
    }

    #[test]
    fn the_first_failure_is_blamed_with_its_own_headline() {
        for (id, headline) in [
            ("host", "This machine has no working network connection"),
            ("gateway", "Can't reach the router"),
            ("isp", "Your internet provider's connection is down"),
            ("internet", "The internet is unreachable"),
            ("web", "Web traffic is being intercepted"),
        ] {
            let v = diagnose(&fail_at(id));
            assert_eq!(v.severity, Severity::Down, "{id}");
            assert_eq!(v.blame.as_deref(), Some(id));
            assert_eq!(v.headline, headline);
            assert!(v.fix_hint.is_some(), "{id} has a next step");
        }
    }

    #[test]
    fn dns_failure_reads_differently_when_the_internet_answers_by_ip() {
        let v = diagnose(&fail_at("dns"));
        assert_eq!(v.headline, "DNS is failing — the internet is reachable by IP");
        // When the internet hop isn't known to pass, don't claim it does.
        let v = diagnose(&with(fail_at("dns"), "internet", |h| h.status = Status::Warn));
        assert_eq!(v.headline, "DNS is failing");
    }

    #[test]
    fn a_failure_outranks_an_earlier_warning() {
        let hops = with(fail_at("isp"), "gateway", |h| h.status = Status::Warn);
        let v = diagnose(&hops);
        assert_eq!((v.severity, v.blame.as_deref()), (Severity::Down, Some("isp")));
    }

    #[test]
    fn confidence_follows_the_blamed_hops_check_count() {
        let one = diagnose(&fail_at("isp"));
        assert_eq!(one.confidence, Confidence::Medium);
        let check = |name: &str| Check { name: name.into(), status: Status::Fail, detail: String::new(), rtt_ms: None };
        let two = diagnose(&with(fail_at("isp"), "isp", |h| h.checks = vec![check("TTL 2"), check("TTL 3")]));
        assert_eq!(two.confidence, Confidence::High);
    }

    #[test]
    fn the_first_degraded_hop_is_blamed_as_loss_or_slowness() {
        let lossy = with(path(), "gateway", |h| {
            h.status = Status::Warn;
            h.metrics.loss_pct = Some(9.0);
        });
        let v = diagnose(&lossy);
        assert_eq!((v.severity, v.confidence), (Severity::Degraded, Confidence::Medium));
        assert_eq!(v.blame.as_deref(), Some("gateway"));
        assert_eq!(v.headline, "Packet loss on your local network (Wi-Fi or LAN)");
        assert!(v.detail.contains("9%"), "{}", v.detail);

        let slow = with(path(), "isp", |h| {
            h.status = Status::Warn;
            h.summary = "33.8 ms, no loss".into();
        });
        let v = diagnose(&slow);
        assert_eq!(v.headline, "Slow at your internet provider");
        assert!(v.detail.contains("33.8 ms"), "{}", v.detail);
        assert!(v.fix_hint.as_deref().unwrap_or_default().contains("speed test"));
    }

    #[test]
    fn degraded_headlines_name_each_side() {
        for (id, side) in [("internet", "reaching the internet"), ("dns", "in name lookups"), ("web", "in web requests")] {
            let v = diagnose(&with(path(), id, |h| h.status = Status::Warn));
            assert_eq!(v.headline, format!("Slow {side}"));
        }
    }

    #[test]
    fn an_inferred_isp_failure_has_low_confidence() {
        let hops = with(fail_at("isp"), "isp", |h| {
            h.summary = "inferred — nothing past the gateway answers".into();
            h.evidence = vec![crate::model::Evidence { key: "method".into(), value: "inferred from internet reachability (TTL probes need a raw socket)".into() }];
        });
        let v = diagnose(&hops);
        assert_eq!((v.severity, v.confidence), (Severity::Down, Confidence::Low));
        assert!(v.confidence_reason.as_deref().unwrap_or_default().contains("couldn't be probed"), "{:?}", v.confidence_reason);
    }

    #[test]
    fn one_broken_address_family_gets_its_own_headline() {
        let v = diagnose(&with(path(), "internet", |h| {
            h.status = Status::Warn;
            h.summary = "IPv6 broken, IPv4 works (9.1 ms, no loss)".into();
        }));
        assert_eq!(v.headline, "IPv6 is broken; IPv4 still works");
        assert!(v.fix_hint.as_deref().unwrap_or_default().contains("IPv6"));
        let v = diagnose(&with(path(), "internet", |h| {
            h.status = Status::Warn;
            h.summary = "IPv4 broken, IPv6 works (9.1 ms, no loss)".into();
        }));
        assert_eq!(v.headline, "IPv4 is broken; IPv6 still works");
    }

    #[test]
    fn a_broken_family_is_named_as_a_split_not_as_loss() {
        let v = diagnose(&with(path(), "internet", |h| {
            h.status = Status::Warn;
            h.summary = "IPv6 broken, IPv4 works (9.1 ms, 50% loss)".into();
            h.metrics.loss_pct = Some(50.0);
            h.checks = ["Cloudflare", "Google"]
                .iter()
                .flat_map(|n| {
                    [
                        Check { name: format!("{n} v4"), status: Status::Pass, detail: String::new(), rtt_ms: Some(9.1) },
                        Check { name: format!("{n} v6"), status: Status::Fail, detail: String::new(), rtt_ms: None },
                    ]
                })
                .collect();
        }));
        assert_eq!(v.pattern, Some(Pattern::Ipv6Broken));
        let bottom = v.bottom_line.unwrap();
        assert!(bottom.contains("IPv4 connection are fine"), "{bottom}");
        assert!(!bottom.contains("lossy"), "{bottom}");
        let step = v.steps.iter().find(|s| s.hop == "internet").unwrap();
        assert_eq!(step.saw, "IPv4: 2 of 2 services connected, 9.1 ms. IPv6: 0 of 2 services connected");
        assert!(v.confidence_reason.unwrap().contains("IPv6 failed at every service"));
    }

    #[test]
    fn dns_failing_with_public_resolvers_up_says_whose_it_might_be() {
        let v = diagnose(&with(fail_at("dns"), "dns", |h| {
            h.target = Some("192.168.1.1".into());
            h.checks = vec![
                Check { name: "System resolver".into(), status: Status::Fail, detail: String::new(), rtt_ms: None },
                Check { name: "Cloudflare 1.1.1.1".into(), status: Status::Pass, detail: String::new(), rtt_ms: Some(11.0) },
            ];
        }));
        assert_eq!(v.pattern, Some(Pattern::DnsOnly));
        let bottom = v.bottom_line.unwrap();
        assert!(bottom.contains("(192.168.1.1)") && bottom.contains("can't see"), "{bottom}");
    }

    #[test]
    fn each_kind_of_break_has_a_pattern() {
        assert_eq!(diagnose(&path()).pattern, None);
        assert_eq!(diagnose(&fail_at("gateway")).pattern, Some(Pattern::WifiLocal));
        assert_eq!(diagnose(&fail_at("isp")).pattern, Some(Pattern::IspDown));
        assert_eq!(diagnose(&fail_at("internet")).pattern, Some(Pattern::InternetDown));
        assert_eq!(diagnose(&fail_at("web")).pattern, Some(Pattern::Portal));
        let slow = diagnose(&with(path(), "internet", |h| h.status = Status::Warn));
        assert_eq!(slow.pattern, Some(Pattern::Congestion));
    }

    #[test]
    fn a_warning_about_a_host_port_explains_the_cable() {
        let hops = with(path(), "host", |h| {
            h.status = Status::Warn;
            h.checks = vec![Check { name: "eth0 speed".into(), status: Status::Warn, detail: "eth0 linked at 100 Mbps".into(), rtt_ms: None }];
        });
        let v = diagnose(&hops);
        assert_eq!(v.severity, Severity::Degraded);
        assert_eq!(v.headline, "eth0 linked at 100 Mbps");
        assert!(v.fix_hint.as_deref().unwrap_or_default().contains("cable"));
        // An unknown port check falls back to the generic wording.
        let hops = with(path(), "host", |h| {
            h.status = Status::Warn;
            h.checks = vec![Check { name: "eth0 mystery".into(), status: Status::Warn, detail: "?".into(), rtt_ms: None }];
        });
        assert_eq!(diagnose(&hops).headline, "Slow on your local network (Wi-Fi or LAN)");
    }
}

#[cfg(test)]
mod target_tests {
    use super::*;

    fn target(name: &str, critical: bool, status: Status) -> Target {
        Target {
            id: format!("target:{}", name.to_lowercase()),
            name: name.into(),
            check: "tcp://nas.local:445".into(),
            kind: "tcp".into(),
            critical,
            status,
            detail: "connection refused".into(),
            rtt_ms: None,
            loss_pct: None,
        }
    }

    fn healthy() -> Verdict {
        Verdict {
            severity: Severity::Healthy,
            headline: "Everything looks good".into(),
            detail: String::new(),
            blame: None,
            confidence: Confidence::High,
            fix_hint: None,
            method: "m".into(),
            bottom_line: None,
            confidence_reason: None,
            steps: vec![],
            held_cycles: None,
            pattern: None,
        }
    }

    #[test]
    fn a_broken_path_keeps_the_headline() {
        let down = Verdict { severity: Severity::Down, headline: "Can't reach the router".into(), blame: Some("gateway".into()), ..healthy() };
        let v = with_targets(down, &[target("NAS", true, Status::Fail)]);
        assert_eq!((v.severity, v.blame.as_deref()), (Severity::Down, Some("gateway")));
    }

    #[test]
    fn a_failing_target_outranks_a_slow_one_and_counts_the_rest() {
        let v = with_targets(healthy(), &[target("Printer", true, Status::Warn), target("NAS", true, Status::Fail), target("Pi-hole", true, Status::Warn)]);
        assert_eq!(v.blame.as_deref(), Some("target:nas"));
        assert_eq!(v.headline, "NAS is unreachable (and 2 more targets)");
        let v = with_targets(healthy(), &[target("Printer", true, Status::Warn)]);
        assert_eq!(v.headline, "Printer is slow");
        assert_eq!(v.steps.last().map(|s| s.hop.as_str()), Some("target:printer"));
        assert!(v.bottom_line.as_deref().unwrap_or_default().contains("Printer itself"));
    }

    #[test]
    fn a_target_macos_blocks_is_not_blamed() {
        let nas = Target { detail: format!("TCP :445 to 192.0.2.5: {LOCAL_NETWORK_BLOCKED}"), ..target("NAS", true, Status::Fail) };
        let v = with_targets(healthy(), &[nas]);
        assert_eq!((v.severity, v.confidence), (Severity::Degraded, Confidence::High));
        assert_eq!(v.headline, "macOS is blocking access to NAS");
        assert!(v.fix_hint.as_deref().unwrap_or_default().contains("Local Network"));
        let said = format!("{:?} {:?} {:?}", v.bottom_line, v.confidence_reason, v.steps);
        assert!(!said.contains("NAS itself"), "{said}");
    }

    #[test]
    fn only_critical_targets_degrade() {
        let v = with_targets(healthy(), &[target("Printer", false, Status::Fail)]);
        assert_eq!(v.severity, Severity::Healthy);
        let v = with_targets(healthy(), &[target("Printer", false, Status::Fail), target("NAS", true, Status::Fail)]);
        assert_eq!(v.severity, Severity::Degraded);
        assert_eq!(v.blame.as_deref(), Some("target:nas"));
        assert_eq!(v.headline, "NAS is unreachable");
    }
}
