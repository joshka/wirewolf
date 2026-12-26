//! Network probes, speed tests, and history storage for wirewolf.
//!
//! [`run`] is the live driver: it probes the path on an interval, publishes snapshots and samples
//! into a [`Hub`] with the same shapes the demo driver uses, runs scheduled and on-demand speed
//! tests, and keeps history in SQLite.
//!
//! This crate is part of [wirewolf](https://github.com/joshka/wirewolf), a self-hosted network
//! diagnostics service. Most people want the `wirewolf` crate, which installs the binary
//! (`cargo install wirewolf`). This crate's API is internal and may change in any release.

use std::sync::Arc;
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use wirewolf_core::config::{Config, SpreadDetail};
use wirewolf_core::diagnose::{diagnose_with, with_targets};
use wirewolf_core::model::{API_VERSION, ActivityKind, Meta, Sample, Severity, Snapshot, Status};
use wirewolf_core::{Command, Hub};

pub mod assess;
mod http;
pub mod icmp;
pub mod local_network;
pub mod measure;
pub mod notify;
pub mod ports;
pub mod speed;
pub mod store;
pub mod targets;

pub use speed::Backend;

pub fn meta() -> Meta {
    Meta {
        version: env!("CARGO_PKG_VERSION").into(),
        api_version: API_VERSION.into(),
        mode: "live".into(),
        host: hostname(),
        scenarios: vec![],
        scenario: None,
        monitoring_since: None,
        instance: None,
    }
}

fn hostname() -> String {
    std::env::var("WIREWOLF_HOSTNAME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let mut buf = [0u8; 256];
            // SAFETY: the buffer is valid for its length; gethostname NUL-terminates on success.
            (unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0)
                .then(|| String::from_utf8_lossy(buf.split(|b| *b == 0).next().unwrap_or_default()).into_owned())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "wirewolf".into())
}

/// Hub history only covers this much; older rows stay in SQLite.
const LOAD_WINDOW: SignedDuration = SignedDuration::from_hours(48);

/// Opens the store, loads history into the hub, and starts writing new history. Call before
/// [`run`] so the API serves history from the first request.
///
/// An empty `storage.db` keeps history in memory only.
pub fn attach_store(hub: &Hub, config: &Config) -> anyhow::Result<()> {
    let db = &config.storage.db;
    let store = if db.as_os_str().is_empty() { store::Store::in_memory()? } else { store::Store::open(db)? };
    let history = store.load(Timestamp::now() - LOAD_WINDOW, 500)?;
    tracing::info!(
        "loaded {} samples, {} speed runs, {} incidents from {}",
        history.samples.len(),
        history.speed.len(),
        history.incidents.len(),
        if db.as_os_str().is_empty() { "memory".into() } else { db.display().to_string() }
    );
    // Watching starts now if nothing older is stored.
    hub.update_meta(|m| m.monitoring_since = Some(history.first_sample.unwrap_or_else(Timestamp::now)));
    let instance = store.instance()?;
    hub.update_meta(|m| m.instance = Some(instance));
    hub.load_history(history.samples, history.speed, history.incidents);
    hub.load_activity(history.activity);
    if let Some((id, last)) = history.resumed {
        let gap = Timestamp::now().duration_since(last).as_secs().max(0);
        let gap = if gap < 120 { format!("{gap} s") } else { format!("{} min", gap / 60) };
        hub.record(ActivityKind::Incident, format!("Incident {id} continues after a restart; nothing was measured for {gap}"), Some(id), None);
    }
    if !history.interrupted.is_empty() {
        tokio::spawn(notify::interrupted(hub.clone(), history.interrupted));
    }
    // A database in memory can't be opened twice, so history then stops at what the hub keeps.
    if !db.as_os_str().is_empty() {
        hub.set_archive(std::sync::Arc::new(store::Reader::open(db)?));
    }
    let retention = store::Retention::from_config(&config.storage)?;
    tokio::spawn(store::follow(hub.clone(), store, retention));
    Ok(())
}

/// Checks the parts of a config that serde can't, such as target URLs and the speed backend.
pub fn validate(config: &Config) -> anyhow::Result<()> {
    targets::parse_all(&config.targets).map_err(anyhow::Error::msg)?;
    config.speed.backend.parse::<Backend>().map_err(anyhow::Error::msg)?;
    Ok(())
}

/// [`validate`] per field, for the config editor: each bad target is reported under its own key.
pub fn field_errors(config: &Config) -> Vec<wirewolf_core::editor::FieldError> {
    use wirewolf_core::editor::FieldError;
    let mut errors: Vec<FieldError> = config
        .targets
        .iter()
        .enumerate()
        .filter_map(|(i, t)| targets::parse(&t.check, t.verify_tls).err().map(|e| FieldError::new(format!("targets.{i}.check"), e)))
        .collect();
    // The resolver filter doesn't see IP literals, so check those URLs here.
    let urls = std::iter::once(("web.captive_portal".to_owned(), &config.web.captive_portal)).chain(config.web.sites.iter().enumerate().map(|(i, s)| (format!("web.sites.{i}"), s)));
    for (key, url) in urls {
        let host = reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(|h| h.trim_start_matches('[').trim_end_matches(']').to_owned()));
        if host.and_then(|h| h.parse().ok()).is_some_and(targets::link_local) {
            errors.push(FieldError::new(key, "cloud metadata addresses (169.254.0.0/16) aren't probed"));
        }
    }
    if let Err(e) = config.speed.backend.parse::<Backend>() {
        errors.push(FieldError::new("speed.backend", e));
    }
    errors
}

fn probe_ticker(config: &Config) -> tokio::time::Interval {
    let mut ticker = tokio::time::interval(config.probe.interval.0.max(Duration::from_secs(5)));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker
}

/// `every`, give or take a quarter. A fixed interval would test at the same times each day and
/// could always miss the evening peak; this lets the times drift across the whole day.
fn jittered(every: Duration) -> Duration {
    every.mul_f64(0.75 + fastrand::f64() * 0.5)
}

/// When the next scheduled speed test is due, or `None` if they're off.
fn next_speed_test(hub: &Hub, config: &Config) -> Option<tokio::time::Instant> {
    let every = Some(config.speed.interval.0).filter(|d| !d.is_zero())?;
    // First scheduled run after one interval, unless the history says one is overdue.
    let last = hub.speed_runs().first().map(|r| r.started);
    let since = last.map(|t| Timestamp::now().duration_since(t).unsigned_abs()).unwrap_or(Duration::MAX);
    let first = jittered(every).saturating_sub(since).max(Duration::from_secs(60));
    Some(tokio::time::Instant::now() + first)
}

/// Probes forever, publishing into the hub.
pub async fn run(hub: Hub, mut config: Arc<Config>) {
    let mut commands = hub.take_commands().expect("the live driver needs the command receiver");
    let mut prober = match measure::Prober::new(config.clone()) {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("can't start probes: {e}");
            return;
        }
    };
    let capability = match prober.icmp() {
        Some(i) if i.can_trace() => format!("ICMP available ({i:?}); gateway and ISP probes use ICMP"),
        Some(i) => format!("ICMP available ({i:?}) without TTL replies; the ISP hop is inferred"),
        None => "ICMP unavailable; the gateway uses TCP connects and the ISP hop is inferred".into(),
    };
    tracing::info!("{capability}");
    log_settings(&config);
    // Only when it differs from the last run, so restarts don't fill the timeline.
    if !hub.activity().iter().find(|a| a.kind == ActivityKind::Probe).is_some_and(|a| a.message == capability) {
        hub.record(ActivityKind::Probe, capability, None, None);
    }
    tokio::spawn(notify::run(hub.clone()));
    let mut ticker = probe_ticker(&config);
    let mut speed_due = next_speed_test(&hub, &config);
    let mut upstream_fault = false;
    // Logged when they change, not every cycle: a fault that lasts an hour is two lines.
    let mut last_verdict: Option<(Severity, String)> = None;
    let mut last_status: std::collections::HashMap<String, Status> = std::collections::HashMap::new();
    loop {
        tokio::select! {
            _ = ticker.tick() => {
                // A running speed test saturates the link; probing now would blame the network
                // for our own load.
                if hub.speed_running() {
                    tracing::debug!("skipping probe cycle during speed test");
                    continue;
                }
                let started = std::time::Instant::now();
                // Each probe is bounded; this backstop keeps the loop alive even if a cycle isn't.
                let Ok((measurements, targets)) = tokio::time::timeout(std::time::Duration::from_secs(60), prober.cycle(upstream_fault)).await else {
                    tracing::warn!("probe cycle didn't finish within 60s; skipped");
                    continue;
                };
                let at = Timestamp::now();
                let hops = assess::hops(&measurements);
                // Sweep the path next cycle when the break is past the gateway.
                upstream_fault = hops.iter().find(|h| h.id == "gateway").is_some_and(|h| h.status == Status::Pass)
                    && hops.iter().any(|h| matches!(h.id.as_str(), "isp" | "internet") && matches!(h.status, Status::Fail | Status::Warn));
                for hop in &hops {
                    let mut sample = Sample::of(at, &hop.id, hop.status, &hop.metrics);
                    if config.probe.spread == SpreadDetail::Band {
                        sample.spread = sample.spread.without_grades();
                    }
                    hub.push_sample(sample);
                }
                for t in &targets {
                    hub.push_sample(Sample { at, hop: t.id.clone(), status: t.status, rtt_ms: t.rtt_ms, jitter_ms: None, loss_pct: t.loss_pct, spread: Default::default(), span_s: None });
                }
                if tracing::enabled!(tracing::Level::DEBUG) {
                    let ms = |v: Option<f64>| v.map(|v| format!(" {v:.1}ms")).unwrap_or_default();
                    let path: Vec<String> = hops.iter().map(|h| format!("{} {:?}{}", h.id, h.status, ms(h.metrics.rtt_ms)).to_lowercase()).chain(targets.iter().map(|t| format!("{} {:?}{}", t.id, t.status, ms(t.rtt_ms)).to_lowercase())).collect();
                    tracing::debug!(took_ms = started.elapsed().as_millis() as u64, sweep_next = upstream_fault, "cycle: {}", path.join(", "));
                }
                for (id, status, detail) in hops.iter().map(|h| (&h.id, h.status, &h.summary)).chain(targets.iter().map(|t| (&t.id, t.status, &t.detail))) {
                    if status != Status::Pass {
                        tracing::trace!(check = %id, ?status, "{detail}");
                    }
                    if last_status.insert(id.clone(), status).is_some_and(|was| was != status) {
                        tracing::debug!(check = %id, "{id} {status:?}: {detail}");
                    }
                }
                let verdict = with_targets(diagnose_with(&hops, &measurements.thresholds), &targets);
                let key = (verdict.severity, verdict.headline.clone());
                if last_verdict.as_ref() != Some(&key) {
                    match verdict.severity {
                        Severity::Healthy if last_verdict.is_none() => tracing::info!("first check: {}", verdict.headline),
                        Severity::Healthy => tracing::info!("recovered: {}", verdict.headline),
                        severity => tracing::warn!(?severity, "{}", verdict.headline),
                    }
                    last_verdict = Some(key);
                }
                hub.publish_snapshot(Snapshot { at, verdict, hops, open_incident: None, targets });
            }
            _ = async { tokio::time::sleep_until(speed_due.unwrap()).await }, if speed_due.is_some() => {
                start_speed(&hub, &config, None);
                speed_due = Some(tokio::time::Instant::now() + jittered(config.speed.interval.0));
            }
            Some(command) = commands.recv() => match command {
                Command::RunSpeedTest(backend) => start_speed(&hub, &config, backend.as_deref()),
                Command::SetScenario(_) => {}
                Command::TestNotification(actor) => drop(tokio::spawn(notify::test(hub.clone(), actor))),
                Command::ApplyConfig(new) => match measure::Prober::new(new.clone()) {
                    Ok(p) => {
                        tracing::info!("applying saved settings from the next cycle");
                        log_settings(&new);
                        if new.probe.interval != config.probe.interval {
                            ticker = probe_ticker(&new);
                        }
                        if new.speed.interval != config.speed.interval {
                            speed_due = next_speed_test(&hub, &new);
                        }
                        prober = p;
                        config = new;
                    }
                    Err(e) => tracing::error!("can't apply saved settings: {e}"),
                },
            }
        }
    }
}

/// One line with the settings that shape the probes and how much they log, never secrets.
fn log_settings(config: &Config) {
    tracing::info!(
        "probing every {:#}, {} targets, {} sites; speed test {}; history {}, every sample for {}, hourly for {}",
        jiff::SignedDuration::try_from(config.probe.interval.0).unwrap_or_default(),
        config.targets.len(),
        config.web.sites.len(),
        if config.speed.interval.0.is_zero() { "off".to_owned() } else { format!("{} about every {:#}", config.speed.backend, jiff::SignedDuration::try_from(config.speed.interval.0).unwrap_or_default()) },
        if config.storage.db.as_os_str().is_empty() { "in memory".to_owned() } else { config.storage.db.display().to_string() },
        config.storage.retention,
        config.storage.hourly_retention,
    );
}

/// `backend` overrides the configured one for this run.
fn start_speed(hub: &Hub, config: &Config, backend: Option<&str>) {
    if hub.speed_running() {
        return;
    }
    let backend = backend.unwrap_or(&config.speed.backend).parse().unwrap_or(Backend::Cloudflare);
    let cf = speed::CloudflareConfig { streams: config.speed.streams.max(1), duration: config.speed.duration.0.max(Duration::from_secs(2)) };
    let server = Some(config.speed.server.clone()).filter(|s| !s.is_empty());
    tracing::info!("starting {} speed test", backend.name());
    tokio::spawn(speed::run(hub.clone(), backend, cf, server));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_tests_drift_within_a_quarter_of_the_interval() {
        let every = Duration::from_secs(6 * 60 * 60);
        let gaps: Vec<Duration> = (0..1000).map(|_| jittered(every)).collect();
        assert!(gaps.iter().all(|g| (every.mul_f64(0.75)..=every.mul_f64(1.25)).contains(g)));
        assert!(gaps.iter().any(|g| *g < every) && gaps.iter().any(|g| *g > every));
    }
}
