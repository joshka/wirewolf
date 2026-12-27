//! Slow name lookups: whether another resolver is faster, and what to say about it.
//!
//! The DNS hop times this machine's resolver and public ones side by side. If a public one is
//! clearly faster, the resolver is the problem and switching helps. If none is, the delay is
//! shared by every lookup and switching wouldn't. Each part of the verdict (detail, hint,
//! pattern, confidence, and steps) takes its wording from here so they agree.

use std::net::IpAddr;

use crate::explain::ms;
use crate::model::{Confidence, Hop, HopKind, Status};

/// A resolver is clearly faster when it takes at most this share of the time, and saves at least
/// [`MIN_SAVING_MS`]. Each resolver is timed once per cycle, so small gaps are noise.
const CLEARLY_FASTER: f64 = 2.0 / 3.0;
const MIN_SAVING_MS: f64 = 10.0;

/// Slow lookups through this machine's resolver, against the others tried in the same cycle.
pub(crate) struct SlowLookups<'a> {
    /// This machine's resolvers.
    system: Vec<IpAddr>,
    system_ms: f64,
    others: Others<'a>,
}

enum Others<'a> {
    /// The fastest of them is clearly faster than this machine's resolver.
    Faster { name: &'a str, ms: f64 },
    /// They answered, none clearly faster.
    NoFaster { names: Vec<&'a str>, fastest: f64, slowest: f64 },
    /// Some were tried, but none gave a good answer.
    Unanswered,
    /// There were no others to try.
    Untried,
}

impl<'a> SlowLookups<'a> {
    /// `None` unless `hop` is a DNS hop that's degraded only because its lookups are slow, which
    /// the live assess step words "slow: 453.0 ms via …".
    pub fn of(hop: &'a Hop) -> Option<Self> {
        let slow = hop.kind == HopKind::Dns && hop.status == Status::Warn && hop.summary.starts_with("slow:");
        if !slow || hop.metrics.loss_pct.is_some_and(|l| l >= 1.0) {
            return None;
        }
        let system_ms = hop.metrics.rtt_ms?;
        // The target lists them with labels: "192.0.2.1 (your router, Pi-hole), 192.0.2.2".
        let system: Vec<IpAddr> = hop.target.as_deref().unwrap_or_default().split([' ', ',']).filter_map(|word| word.parse().ok()).collect();
        // This machine may already use one of the public resolvers, which is then no comparison.
        // Their checks are named "Cloudflare 1.1.1.1".
        let in_use = |name: &str| name.rsplit(' ').next().and_then(|a| a.parse().ok()).is_some_and(|a: IpAddr| system.contains(&a));
        let tried: Vec<_> = hop.checks.iter().filter(|c| !c.name.starts_with("System") && !in_use(&c.name)).collect();
        let mut answered: Vec<(&str, f64)> = tried.iter().filter(|c| c.status == Status::Pass).filter_map(|c| Some((c.name.as_str(), c.rtt_ms?))).collect();
        answered.sort_by(|a, b| a.1.total_cmp(&b.1));
        let others = match (answered.first(), answered.last()) {
            (Some(&(name, ms)), _) if ms <= system_ms * CLEARLY_FASTER && system_ms - ms >= MIN_SAVING_MS => Others::Faster { name, ms },
            (Some(&(_, fastest)), Some(&(_, slowest))) => Others::NoFaster { names: answered.iter().map(|a| a.0).collect(), fastest, slowest },
            _ if tried.is_empty() => Others::Untried,
            _ => Others::Unanswered,
        };
        Some(Self { system, system_ms, others })
    }

    /// Whether the evidence points at this machine's resolver.
    pub fn blames_resolver(&self) -> bool {
        matches!(self.others, Others::Faster { .. })
    }

    pub fn confidence(&self) -> Confidence {
        if self.blames_resolver() { Confidence::Medium } else { Confidence::Low }
    }

    /// What was measured, with the numbers.
    pub fn detail(&self) -> String {
        let time = ms(self.system_ms);
        let system = match self.system[..] {
            [] => format!("This machine's resolver took {time}"),
            [ip] => format!("This machine's resolver ({ip}) took {time}"),
            _ => format!("This machine's resolvers ({}) took {time}", self.system.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")),
        };
        match &self.others {
            Others::Faster { name, ms: t } => format!("{system}; {name} took {}.", ms(*t)),
            Others::NoFaster { names, fastest, slowest } => match names[..] {
                [name] => format!("{system}, and {name} was no faster ({}).", ms(*fastest)),
                _ => format!("{system}, and the {} others tried were no faster ({}).", names.len(), range(*fastest, *slowest)),
            },
            Others::Unanswered => format!("{system}. The other resolvers tried gave no good answer, so there's nothing to compare it with."),
            Others::Untried => format!("{system}. No other resolver was tried, so there's nothing to compare it with."),
        }
    }

    pub fn fix_hint(&self) -> String {
        match &self.others {
            Others::Faster { name, .. } => format!("If it stays faster over a few checks, switch DNS to {name} on the router or this machine. You'd lose any ad blocking or private names the current resolver provides."),
            Others::NoFaster { .. } => "Check whether this machine is busy, or something on your network is using the whole connection, then check again. Switching resolvers is unlikely to help.".into(),
            Others::Unanswered => "Restart the router if it stays slow. This network may block other resolvers, so test one before switching to it.".into(),
            Others::Untried => "Add a public resolver such as 1.1.1.1 to dns.resolvers in the config, so wirewolf can tell whether switching would help.".into(),
        }
    }

    pub fn bottom_line(&self) -> String {
        let conclusion = match self.others {
            Others::Faster { .. } => "Your connection works, but the resolver this machine uses is slow, so new sites are slow to start. If that's your router, it may be waiting on your provider's DNS.",
            Others::NoFaster { .. } => "Lookups are slow whichever resolver is asked, so new sites are slow to start. The delay is probably shared by every lookup: the connection, or this machine being busy.",
            Others::Unanswered | Others::Untried => "New sites are slow to start. It could be the resolver, the connection, or this machine being busy.",
        };
        format!("{} {conclusion}", self.detail())
    }

    /// What the DNS step tells the reader.
    pub fn means(&self) -> &'static str {
        match self.others {
            Others::Faster { .. } => "Another resolver answered much faster over the same connection, so the delay is in the resolver this machine uses.",
            Others::NoFaster { .. } => "No other resolver was clearly faster, so the delay probably isn't this machine's resolver but something every lookup shares.",
            Others::Unanswered | Others::Untried => "Lookups are slow, which makes every new site slow to start. With nothing to compare, this doesn't say why.",
        }
    }

    pub fn confidence_reason(&self) -> &'static str {
        match self.others {
            Others::Faster { .. } => "another resolver was clearly faster at the same moment, but each was timed only once and lookup times vary",
            Others::NoFaster { .. } => "lookups are slow through every resolver that answered, but wirewolf can't tell a slow connection from a busy machine",
            Others::Unanswered | Others::Untried => "lookups are slow, but there's no other resolver to compare with, so the cause could be the resolver, the connection, or this machine",
        }
    }
}

/// "534–536 ms", or one number when they round to the same.
fn range(low: f64, high: f64) -> String {
    let (l, h) = (ms(low), ms(high));
    if l == h { l } else { format!("{}–{h}", l.trim_end_matches(" ms")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnose::diagnose;
    use crate::model::{Check, HopMetrics, Pattern, Severity, Verdict};

    const PUBLIC: [&str; 3] = ["Cloudflare 1.1.1.1", "Google 8.8.8.8", "Quad9 9.9.9.9"];

    /// The verdict when `server` takes `system_ms` and each other resolver answers or fails.
    fn verdict(server: &str, system_ms: f64, others: &[(&str, Option<f64>)]) -> Verdict {
        let check = |name: &str, rtt_ms: Option<f64>| Check {
            name: name.into(),
            status: if rtt_ms.is_some() { Status::Pass } else { Status::Fail },
            detail: String::new(),
            rtt_ms,
        };
        let hop = Hop {
            id: "dns".into(),
            kind: HopKind::Dns,
            label: "DNS".into(),
            target: Some(server.into()),
            status: Status::Warn,
            summary: format!("slow: {system_ms:.1} ms via system resolver"),
            metrics: HopMetrics { rtt_ms: Some(system_ms), jitter_ms: None, loss_pct: Some(0.0), spread: Default::default() },
            evidence: vec![],
            checks: std::iter::once(check("System resolver", Some(system_ms))).chain(others.iter().map(|(n, r)| check(n, *r))).collect(),
            interfaces: vec![],
            notes: vec![],
        };
        let v = diagnose(&[hop]);
        assert_eq!((v.severity, v.blame.as_deref()), (Severity::Degraded, Some("dns")));
        assert_eq!(v.headline, "Slow in name lookups");
        v
    }

    fn all(times: [f64; 3]) -> Vec<(&'static str, Option<f64>)> {
        PUBLIC.into_iter().zip(times.map(Some)).collect()
    }

    /// The parts that must agree, for the cases where no resolver is known to be better.
    fn assert_no_switch(v: &Verdict) {
        assert_eq!((v.pattern, v.confidence), (None, Confidence::Low));
        assert!(!v.fix_hint.as_deref().unwrap().contains("switch DNS to"), "{:?}", v.fix_hint);
        assert!(v.confidence_reason.as_deref().unwrap().starts_with("Low: "));
    }

    #[test]
    fn a_clearly_faster_resolver_is_named_with_the_numbers() {
        let v = verdict("192.0.2.1", 453.0, &all([14.0, 12.0, 510.0]));
        assert_eq!(v.detail, "This machine's resolver (192.0.2.1) took 453 ms; Google 8.8.8.8 took 12 ms.");
        assert!(v.fix_hint.unwrap().contains("switch DNS to Google 8.8.8.8"));
        assert_eq!((v.pattern, v.confidence), (Some(Pattern::DnsOnly), Confidence::Medium));
        assert!(v.bottom_line.unwrap().contains("the resolver this machine uses is slow"));
        assert!(v.steps[0].means.contains("in the resolver this machine uses"));
        assert!(v.confidence_reason.unwrap().starts_with("Medium: another resolver was clearly faster"));
    }

    #[test]
    fn equally_slow_resolvers_mean_a_shared_delay() {
        let v = verdict("192.0.2.1", 453.0, &all([534.0, 536.0, 535.0]));
        assert_no_switch(&v);
        assert_eq!(v.detail, "This machine's resolver (192.0.2.1) took 453 ms, and the 3 others tried were no faster (534–536 ms).");
        assert!(v.fix_hint.unwrap().contains("unlikely to help"));
        assert!(v.bottom_line.unwrap().contains("shared by every lookup"));
        assert!(v.steps[0].means.contains("every lookup shares"));
    }

    #[test]
    fn a_slightly_faster_resolver_is_not_worth_switching_to() {
        assert_no_switch(&verdict("192.0.2.1", 453.0, &all([400.0, 380.0, 420.0])));
        // A large share of a tiny delay, under a strict limit.
        assert_no_switch(&verdict("192.0.2.1", 12.0, &all([5.0, 6.0, 7.0])));
    }

    #[test]
    fn with_nothing_to_compare_it_says_so() {
        let v = verdict("192.0.2.1", 453.0, &[]);
        assert_no_switch(&v);
        assert!(v.detail.contains("No other resolver was tried"), "{}", v.detail);
        assert!(v.fix_hint.unwrap().contains("dns.resolvers"));

        let v = verdict("192.0.2.1", 453.0, &PUBLIC.map(|n| (n, None)));
        assert_no_switch(&v);
        assert!(v.detail.contains("gave no good answer"), "{}", v.detail);
        assert!(v.fix_hint.unwrap().contains("may block"));
    }

    #[test]
    fn the_resolver_in_use_is_not_an_alternative_to_itself() {
        let v = verdict("192.0.2.1 (your router, Pi-hole (pi-hole-v2.90)), 1.1.1.1 (Cloudflare)", 453.0, &[("Cloudflare 1.1.1.1", Some(12.0)), ("Google 8.8.8.8", Some(460.0))]);
        assert_no_switch(&v);
        assert_eq!(v.detail, "This machine's resolvers (192.0.2.1, 1.1.1.1) took 453 ms, and Google 8.8.8.8 was no faster (460 ms).");
    }
}
