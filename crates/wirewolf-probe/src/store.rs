//! SQLite history: samples, speed runs, incidents, and the activity timeline.
//!
//! The store follows the hub's event stream rather than hooking into it, so the hub stays
//! storage-agnostic: samples, finished speed runs, and every incident change are written as they
//! are broadcast. At startup [`Store::load`] returns recent history for [`Hub::load_history`].
//!
//! History is kept in tiers (`[storage]` in the config): every sample for `retention`, hourly and
//! daily summaries for longer. Summaries are written as each hour and day closes, always from
//! the raw samples, so they can be dropped and rebuilt while those samples are still kept.

use std::path::Path;
use std::time::Duration;

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan};
use rusqlite::{Connection, OptionalExtension, params};
use tokio::sync::broadcast::error::RecvError;
use wirewolf_core::Hub;
use wirewolf_core::config::Storage;
use wirewolf_core::model::{Activity, Event, Incident, Sample, Spread, SpeedRun, SpeedState, Status};

#[derive(Debug)]
pub struct Store {
    conn: Connection,
    /// Where days start, for daily summaries.
    tz: TimeZone,
}

/// How long each tier of history is kept.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Retention {
    /// Every sample, and the activity timeline.
    pub raw: SignedDuration,
    /// Hourly summaries, incidents, speed runs, and samples around incidents. Never less than
    /// `raw`.
    pub hourly: SignedDuration,
    /// Daily summaries, or `None` to keep them forever. Never less than `hourly`.
    pub daily: Option<SignedDuration>,
    /// Keep samples within [`INCIDENT_MARGIN`] of an incident as long as `hourly`.
    pub incident_detail: bool,
}

impl Retention {
    pub fn from_config(s: &Storage) -> anyhow::Result<Self> {
        let raw = SignedDuration::try_from(s.retention.0)?;
        let hourly = SignedDuration::try_from(s.hourly_retention.0)?.max(raw);
        let daily = Some(SignedDuration::try_from(s.daily_retention.0)?).filter(|d| !d.is_zero()).map(|d| d.max(hourly));
        Ok(Self { raw, hourly, daily, incident_detail: s.incident_detail })
    }
}

/// How much of the samples before and after an incident `incident_detail` keeps.
pub const INCIDENT_MARGIN: SignedDuration = SignedDuration::from_hours(1);

/// A summary tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Hour,
    Day,
}

impl Tier {
    fn key(self) -> &'static str {
        match self {
            Tier::Hour => "hour",
            Tier::Day => "day",
        }
    }
}

/// Names the `rollups` table's columns. A database with another layout drops the table, and
/// the summaries are written again from the samples.
const ROLLUPS_LAYOUT: &str = "2";

/// Bins in [`Rollup::hist`].
pub const HIST_BINS: usize = 16;

/// The [`HIST_BINS`] bin a round trip falls in: bin 0 is under 0.25 ms, then each bin doubles
/// (0.25–0.5, 0.5–1, 1–2 ms…), and the last holds everything from 4 s up.
pub fn hist_bin(rtt_ms: f64) -> usize {
    if rtt_ms < 0.25 { 0 } else { ((rtt_ms * 4.0).log2().floor() as usize + 1).min(HIST_BINS - 1) }
}

/// One hop's samples over an hour or a day.
#[derive(Debug, Clone, PartialEq)]
pub struct Rollup {
    pub start: Timestamp,
    pub hop: String,
    pub samples: u32,
    /// Samples with a round trip, that is, the hop answered.
    pub answered: u32,
    /// The mean, median, and 95th percentile of the samples' round trips, which are each a
    /// burst's median.
    pub rtt_avg: Option<f64>,
    pub rtt_p50: Option<f64>,
    pub rtt_p95: Option<f64>,
    /// The fastest and slowest single probe, from each burst's spread, or the fastest and
    /// slowest median for samples from before the spread was kept.
    pub rtt_min: Option<f64>,
    pub rtt_max: Option<f64>,
    pub jitter_avg: Option<f64>,
    /// Mean loss, weighted by probes sent when every sample says how many.
    pub loss_pct: Option<f64>,
    /// Probes sent, when any sample says.
    pub sent: Option<u32>,
    /// The worst status of any sample.
    pub worst: Status,
    /// Round trips counted into [`hist_bin`] bins, so a percentile nobody thought of yet can still
    /// be estimated once the samples are gone.
    pub hist: [u32; HIST_BINS],
}

impl Rollup {
    fn of(start: Timestamp, hop: String, samples: &[Sample]) -> Self {
        let mut rtts: Vec<f64> = samples.iter().filter_map(|s| s.rtt_ms).collect();
        rtts.sort_by(f64::total_cmp);
        let rank = |p: f64| rtts.get(((p * rtts.len() as f64).ceil() as usize).saturating_sub(1)).copied();
        let mean = |v: &[f64]| (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64);
        let mut hist = [0; HIST_BINS];
        for r in &rtts {
            hist[hist_bin(*r)] += 1;
        }
        let answered = samples.iter().filter(|s| s.rtt_ms.is_some());
        let rtt_min = answered.clone().filter_map(|s| s.spread.rtt_min_ms.or(s.rtt_ms)).min_by(f64::total_cmp);
        let rtt_max = answered.filter_map(|s| s.spread.rtt_max_ms.or(s.rtt_ms)).max_by(f64::total_cmp);
        let lossy: Vec<&Sample> = samples.iter().filter(|s| s.loss_pct.is_some()).collect();
        let sent: u32 = lossy.iter().filter_map(|s| s.spread.sent).map(u32::from).sum();
        let loss_pct = if sent > 0 && lossy.iter().all(|s| s.spread.sent.is_some()) {
            Some(lossy.iter().map(|s| s.loss_pct.unwrap_or(0.0) * f64::from(s.spread.sent.unwrap_or(0))).sum::<f64>() / f64::from(sent))
        } else {
            mean(&lossy.iter().filter_map(|s| s.loss_pct).collect::<Vec<_>>())
        };
        let jitter: Vec<f64> = samples.iter().filter_map(|s| s.jitter_ms).collect();
        Self {
            start,
            hop,
            samples: samples.len() as u32,
            answered: rtts.len() as u32,
            rtt_avg: mean(&rtts),
            rtt_p50: rank(0.5),
            rtt_p95: rank(0.95),
            rtt_min,
            rtt_max,
            jitter_avg: mean(&jitter),
            loss_pct,
            sent: samples.iter().filter_map(|s| s.spread.sent).map(u32::from).reduce(|a, b| a + b),
            worst: samples.iter().map(|s| s.status).max_by_key(|s| severity(*s)).unwrap_or(Status::Pending),
            hist,
        }
    }

    /// This summary as a [`Sample`] covering `span`, as `/history` serves it.
    pub fn to_sample(&self, span: SignedDuration) -> Sample {
        Sample {
            at: self.start,
            hop: self.hop.clone(),
            status: self.worst,
            rtt_ms: self.rtt_avg,
            jitter_ms: self.jitter_avg,
            loss_pct: self.loss_pct,
            spread: Spread {
                rtt_min_ms: self.rtt_min,
                rtt_p95_ms: self.rtt_p95,
                rtt_max_ms: self.rtt_max,
                sent: self.sent.map(|n| n.min(u32::from(u16::MAX)) as u16),
                ..Spread::default()
            },
            span_s: Some(span.as_secs() as u32),
        }
    }
}

/// How bad a status is, for [`Rollup::worst`].
fn severity(s: Status) -> u8 {
    match s {
        Status::Fail => 4,
        Status::Warn => 3,
        Status::Pass => 2,
        Status::Skip => 1,
        Status::NotApplicable | Status::Pending => 0,
    }
}

/// History loaded at startup.
pub struct History {
    /// The oldest sample kept, which may be older than `samples`.
    pub first_sample: Option<Timestamp>,
    pub samples: Vec<Sample>,
    pub speed: Vec<SpeedRun>,
    pub incidents: Vec<Incident>,
    pub activity: Vec<Activity>,
    /// The incident a short restart interrupted, still open, and when the last sample before
    /// the restart was taken.
    pub resumed: Option<(String, Timestamp)>,
    /// Incidents a previous run left open that were closed on load, because wirewolf was off
    /// too long to say they continued.
    pub interrupted: Vec<Incident>,
}

/// How long wirewolf can be off with an incident open and still pick it up again on restart.
/// An upgrade or a crash restarts within this; anything longer is a gap nobody watched.
pub const RESUME_WITHIN: SignedDuration = SignedDuration::from_mins(10);

impl Store {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> anyhow::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> anyhow::Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS samples (
                 at_ms INTEGER NOT NULL,
                 hop TEXT NOT NULL,
                 status TEXT NOT NULL,
                 rtt_ms REAL,
                 jitter_ms REAL,
                 loss_pct REAL
             );
             CREATE INDEX IF NOT EXISTS samples_at ON samples (at_ms);
             CREATE TABLE IF NOT EXISTS speed_runs (
                 id TEXT PRIMARY KEY,
                 started_ms INTEGER NOT NULL,
                 json TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS incidents (
                 id TEXT PRIMARY KEY,
                 started_ms INTEGER NOT NULL,
                 json TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS activity (
                 id INTEGER PRIMARY KEY,
                 at_ms INTEGER NOT NULL,
                 json TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS activity_at ON activity (at_ms);
             CREATE TABLE IF NOT EXISTS settings (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );",
        )?;
        add_spread_columns(&conn)?;
        // Summaries are rebuilt from the samples rather than migrated. Older summaries than the
        // samples kept are lost, which only matters once a layout outlives `storage.retention`.
        let layout: Option<String> = conn.query_row("SELECT value FROM settings WHERE key = 'rollups'", [], |r| r.get(0)).optional()?;
        if layout.as_deref() != Some(ROLLUPS_LAYOUT) {
            conn.execute_batch("DROP TABLE IF EXISTS rollups")?;
            conn.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('rollups', ?1)", [ROLLUPS_LAYOUT])?;
        }
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS rollups (
                 tier TEXT NOT NULL,
                 start_ms INTEGER NOT NULL,
                 hop TEXT NOT NULL,
                 samples INTEGER NOT NULL,
                 answered INTEGER NOT NULL,
                 rtt_avg REAL,
                 rtt_p50 REAL,
                 rtt_p95 REAL,
                 rtt_min REAL,
                 rtt_max REAL,
                 jitter_avg REAL,
                 loss_pct REAL,
                 sent INTEGER,
                 worst TEXT NOT NULL,
                 hist BLOB NOT NULL,
                 PRIMARY KEY (tier, start_ms, hop)
             ) WITHOUT ROWID;",
        )?;
        Ok(Self { conn, tz: TimeZone::system() })
    }

    /// This install's id, made up and saved the first time it's asked for.
    pub fn instance(&self) -> rusqlite::Result<String> {
        let id = format!("ww-{:08x}", fastrand::u32(..));
        self.conn.execute("INSERT OR IGNORE INTO settings (key, value) VALUES ('instance', ?1)", [id])?;
        self.conn.query_row("SELECT value FROM settings WHERE key = 'instance'", [], |r| r.get(0))
    }

    pub fn insert_sample(&self, s: &Sample) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO samples (at_ms, hop, status, rtt_ms, jitter_ms, loss_pct, rtt_min_ms, rtt_p10_ms, rtt_p25_ms, rtt_p75_ms, rtt_p90_ms, rtt_p95_ms, rtt_max_ms, sent)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                s.at.as_millisecond(),
                s.hop,
                status_str(s.status),
                s.rtt_ms,
                s.jitter_ms,
                s.loss_pct,
                s.spread.rtt_min_ms,
                s.spread.rtt_p10_ms,
                s.spread.rtt_p25_ms,
                s.spread.rtt_p75_ms,
                s.spread.rtt_p90_ms,
                s.spread.rtt_p95_ms,
                s.spread.rtt_max_ms,
                s.spread.sent
            ],
        )?;
        Ok(())
    }

    pub fn upsert_speed(&self, r: &SpeedRun) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO speed_runs (id, started_ms, json) VALUES (?1, ?2, ?3)",
            params![r.id, r.started.as_millisecond(), serde_json::to_string(r)?],
        )?;
        Ok(())
    }

    pub fn upsert_incident(&self, i: &Incident) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO incidents (id, started_ms, json) VALUES (?1, ?2, ?3)",
            params![i.id, i.started.as_millisecond(), serde_json::to_string(i)?],
        )?;
        Ok(())
    }

    pub fn insert_activity(&self, a: &Activity) -> anyhow::Result<()> {
        self.conn.execute("INSERT OR REPLACE INTO activity (id, at_ms, json) VALUES (?1, ?2, ?3)", params![a.id as i64, a.at.as_millisecond(), serde_json::to_string(a)?])?;
        Ok(())
    }

    /// Writes the summary of every hour and day that has closed since the last one written,
    /// from the raw samples. Returns how many summaries were written.
    pub fn roll_up(&self, now: Timestamp) -> anyhow::Result<usize> {
        let mut n = 0;
        for tier in [Tier::Hour, Tier::Day] {
            let last: Option<i64> = self.conn.query_row("SELECT max(start_ms) FROM rollups WHERE tier = ?1", [tier.key()], |r| r.get(0))?;
            let mut start = match last {
                Some(ms) => self.next_start(tier, Timestamp::from_millisecond(ms)?)?,
                None => {
                    let first: Option<i64> = self.conn.query_row("SELECT min(at_ms) FROM samples", [], |r| r.get(0))?;
                    let Some(first) = first else { continue };
                    self.period_start(tier, Timestamp::from_millisecond(first)?)?
                }
            };
            // Only closed periods, so a summary never changes once written.
            let open = self.period_start(tier, now)?;
            while start < open {
                let end = self.next_start(tier, start)?;
                n += self.write_rollups(tier, start, end)?;
                start = end;
            }
        }
        Ok(n)
    }

    /// The start of the hour or local day `t` falls in.
    fn period_start(&self, tier: Tier, t: Timestamp) -> anyhow::Result<Timestamp> {
        Ok(match tier {
            Tier::Hour => Timestamp::from_second(t.as_second().div_euclid(3600) * 3600)?,
            Tier::Day => t.to_zoned_datetime(self.tz.clone()).start_of_day()?.timestamp(),
        })
    }

    /// The start of the period after the one starting at `start`. Days follow the calendar, so
    /// one can be 23 or 25 hours long.
    fn next_start(&self, tier: Tier, start: Timestamp) -> anyhow::Result<Timestamp> {
        Ok(match tier {
            Tier::Hour => start + 1.hour(),
            Tier::Day => start.to_zoned_datetime(self.tz.clone()).checked_add(1.day())?.timestamp(),
        })
    }

    fn write_rollups(&self, tier: Tier, start: Timestamp, end: Timestamp) -> anyhow::Result<usize> {
        let mut stmt = self.conn.prepare_cached("SELECT at_ms, hop, status, rtt_ms, jitter_ms, loss_pct, rtt_min_ms, rtt_p10_ms, rtt_p25_ms, rtt_p75_ms, rtt_p90_ms, rtt_p95_ms, rtt_max_ms, sent FROM samples WHERE at_ms >= ?1 AND at_ms < ?2 ORDER BY hop, at_ms")?;
        let samples = stmt.query_map([start.as_millisecond(), end.as_millisecond()], sample_row)?.collect::<Result<Vec<_>, _>>()?;
        let mut n = 0;
        for hop in samples.chunk_by(|a, b| a.hop == b.hop) {
            let r = Rollup::of(start, hop[0].hop.clone(), hop);
            let hist: Vec<u8> = r.hist.iter().flat_map(|c| c.to_le_bytes()).collect();
            self.conn.execute(
                "INSERT OR REPLACE INTO rollups (tier, start_ms, hop, samples, answered, rtt_avg, rtt_p50, rtt_p95, rtt_min, rtt_max, jitter_avg, loss_pct, sent, worst, hist)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![tier.key(), start.as_millisecond(), r.hop, r.samples, r.answered, r.rtt_avg, r.rtt_p50, r.rtt_p95, r.rtt_min, r.rtt_max, r.jitter_avg, r.loss_pct, r.sent, status_str(r.worst), hist],
            )?;
            n += 1;
        }
        Ok(n)
    }

    /// Summaries in `tier` that start in `since..until`, optionally for one hop, in time order.
    pub fn rollups(&self, tier: Tier, hop: Option<&str>, since: Timestamp, until: Timestamp) -> anyhow::Result<Vec<Rollup>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT start_ms, hop, samples, answered, rtt_avg, rtt_p50, rtt_p95, rtt_min, rtt_max, jitter_avg, loss_pct, sent, worst, hist FROM rollups
             WHERE tier = ?1 AND start_ms >= ?2 AND start_ms < ?3 AND (?4 IS NULL OR hop = ?4) ORDER BY start_ms, hop",
        )?;
        let rows = stmt.query_map(params![tier.key(), since.as_millisecond(), until.as_millisecond(), hop], |row| {
            let blob: Vec<u8> = row.get(13)?;
            let mut hist = [0; HIST_BINS];
            for (bin, bytes) in hist.iter_mut().zip(blob.as_chunks::<4>().0) {
                *bin = u32::from_le_bytes(*bytes);
            }
            Ok(Rollup {
                start: Timestamp::from_millisecond(row.get(0)?).unwrap_or(Timestamp::UNIX_EPOCH),
                hop: row.get(1)?,
                samples: row.get(2)?,
                answered: row.get(3)?,
                rtt_avg: row.get(4)?,
                rtt_p50: row.get(5)?,
                rtt_p95: row.get(6)?,
                rtt_min: row.get(7)?,
                rtt_max: row.get(8)?,
                jitter_avg: row.get(9)?,
                loss_pct: row.get(10)?,
                sent: row.get(11)?,
                worst: parse_status(&row.get::<_, String>(12)?),
                hist,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Samples in `since..=until`, optionally for one hop, in time order.
    pub fn samples(&self, hop: Option<&str>, since: Timestamp, until: Timestamp) -> anyhow::Result<Vec<Sample>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT at_ms, hop, status, rtt_ms, jitter_ms, loss_pct, rtt_min_ms, rtt_p10_ms, rtt_p25_ms, rtt_p75_ms, rtt_p90_ms, rtt_p95_ms, rtt_max_ms, sent FROM samples WHERE at_ms >= ?1 AND at_ms <= ?2 AND (?3 IS NULL OR hop = ?3) ORDER BY at_ms, rowid",
        )?;
        Ok(stmt.query_map(params![since.as_millisecond(), until.as_millisecond(), hop], sample_row)?.collect::<Result<Vec<_>, _>>()?)
    }

    /// Deletes what each tier no longer keeps. Incidents still open are never deleted, and with
    /// `incident_detail` the samples around an incident outlive the rest.
    pub fn prune(&self, now: Timestamp, keep: &Retention) -> anyhow::Result<usize> {
        let raw = (now - keep.raw).as_millisecond();
        let hourly = (now - keep.hourly).as_millisecond();
        let mut n = self.conn.execute("DELETE FROM samples WHERE at_ms < ?1", [hourly])?;
        // Raw samples older than `raw` go, except those near an incident.
        let mut kept = Vec::new();
        if keep.incident_detail {
            let mut stmt = self.conn.prepare("SELECT json FROM incidents WHERE started_ms < ?1")?;
            for json in stmt.query_map([raw], |r| r.get::<_, String>(0))? {
                let Ok(i) = serde_json::from_str::<Incident>(&json?) else { continue };
                let from = (i.started - INCIDENT_MARGIN).as_millisecond();
                let to = (i.ended.unwrap_or(now) + INCIDENT_MARGIN).as_millisecond();
                kept.push((from, to));
            }
        }
        kept.sort_unstable();
        let mut from = i64::MIN;
        for (start, end) in kept {
            if start > from {
                n += self.conn.execute("DELETE FROM samples WHERE at_ms >= ?1 AND at_ms < ?2", [from, start.min(raw)])?;
            }
            from = from.max(end + 1);
        }
        if from < raw {
            n += self.conn.execute("DELETE FROM samples WHERE at_ms >= ?1 AND at_ms < ?2", [from, raw])?;
        }
        n += self.conn.execute("DELETE FROM activity WHERE at_ms < ?1", [raw])?;
        n += self.conn.execute("DELETE FROM speed_runs WHERE started_ms < ?1", [hourly])?;
        n += self.conn.execute("DELETE FROM incidents WHERE started_ms < ?1 AND json_extract(json, '$.ended') IS NOT NULL", [hourly])?;
        n += self.conn.execute("DELETE FROM rollups WHERE tier = 'hour' AND start_ms < ?1", [hourly])?;
        if let Some(daily) = keep.daily {
            n += self.conn.execute("DELETE FROM rollups WHERE tier = 'day' AND start_ms < ?1", [(now - daily).as_millisecond()])?;
        }
        Ok(n)
    }

    /// Loads history for the hub: samples newer than `since`, and the latest speed runs and
    /// incidents. All in time order.
    pub fn load(&self, since: Timestamp, limit: usize) -> anyhow::Result<History> {
        self.load_at(since, limit, Timestamp::now())
    }

    /// [`Store::load`] as of `now`. The newest incident, if a previous run left it open less than
    /// [`RESUME_WITHIN`] before `now`, stays open so this run continues it. Any other incident
    /// left open is closed at the last sample time, since nothing was watching after that.
    pub fn load_at(&self, since: Timestamp, limit: usize, now: Timestamp) -> anyhow::Result<History> {
        let mut stmt = self.conn.prepare("SELECT at_ms, hop, status, rtt_ms, jitter_ms, loss_pct, rtt_min_ms, rtt_p10_ms, rtt_p25_ms, rtt_p75_ms, rtt_p90_ms, rtt_p95_ms, rtt_max_ms, sent FROM samples WHERE at_ms >= ?1 ORDER BY at_ms, rowid")?;
        let samples = stmt
            .query_map([since.as_millisecond()], sample_row)?
            .collect::<Result<Vec<_>, _>>()?;
        let json_rows = |table: &str| -> anyhow::Result<Vec<String>> {
            let sql = format!("SELECT json FROM (SELECT json, started_ms FROM {table} ORDER BY started_ms DESC LIMIT ?1) ORDER BY started_ms");
            let mut stmt = self.conn.prepare(&sql)?;
            Ok(stmt.query_map([limit as i64], |row| row.get(0))?.collect::<Result<Vec<_>, _>>()?)
        };
        let speed = json_rows("speed_runs")?.iter().filter_map(|j| serde_json::from_str::<SpeedRun>(j).ok()).filter(|r| r.state != SpeedState::Running).collect();
        let last_seen: Option<i64> = self.conn.query_row("SELECT max(at_ms) FROM samples", [], |r| r.get(0))?;
        let mut incidents: Vec<Incident> = json_rows("incidents")?.iter().filter_map(|j| serde_json::from_str(j).ok()).collect();
        let last_seen = last_seen.and_then(|ms| Timestamp::from_millisecond(ms).ok());
        let newest = incidents.len().checked_sub(1);
        let mut resumed = None;
        let mut interrupted = Vec::new();
        for (n, incident) in incidents.iter_mut().enumerate().filter(|(_, i)| i.ended.is_none()) {
            let last = last_seen.filter(|t| *t >= incident.started).unwrap_or(incident.started);
            if Some(n) == newest && now.duration_since(last) <= RESUME_WITHIN {
                resumed = Some((incident.id.clone(), last));
                continue;
            }
            incident.ended = Some(last);
            self.upsert_incident(incident)?;
            interrupted.push(incident.clone());
        }
        let mut stmt = self.conn.prepare("SELECT json FROM (SELECT id, json FROM activity ORDER BY id DESC LIMIT ?1) ORDER BY id")?;
        let activity = stmt.query_map([limit as i64], |row| row.get::<_, String>(0))?.filter_map(|j| serde_json::from_str(&j.ok()?).ok()).collect();
        let first: Option<i64> = self.conn.query_row("SELECT min(m) FROM (SELECT min(at_ms) AS m FROM samples UNION ALL SELECT min(start_ms) FROM rollups)", [], |r| r.get(0))?;
        let first_sample = first.and_then(|ms| Timestamp::from_millisecond(ms).ok());
        Ok(History { first_sample, samples, speed, incidents, activity, resumed, interrupted })
    }
}

/// Reads history for the API on its own connection, beside the one [`follow`] writes with.
#[derive(Debug)]
pub struct Reader(std::sync::Mutex<Store>);

impl Reader {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        Ok(Self(std::sync::Mutex::new(Store::open(path)?)))
    }

    fn store(&self) -> std::sync::MutexGuard<'_, Store> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl wirewolf_core::hub::Archive for Reader {
    fn samples(&self, hop: Option<&str>, since: Timestamp, until: Timestamp) -> Result<Vec<Sample>, String> {
        self.store().samples(hop, since, until).map_err(|e| format!("reading history: {e}"))
    }

    fn hourly(&self, hop: Option<&str>, since: Timestamp, until: Timestamp) -> Result<Vec<Sample>, String> {
        let rollups = self.store().rollups(Tier::Hour, hop, since, until).map_err(|e| format!("reading history: {e}"))?;
        Ok(rollups.iter().map(|r| r.to_sample(SignedDuration::from_hours(1))).collect())
    }
}

/// A `samples` row selected as `at_ms, hop, status, rtt_ms, jitter_ms, loss_pct`, then the
/// [`SPREAD_COLUMNS`] in order.
fn sample_row(row: &rusqlite::Row) -> rusqlite::Result<Sample> {
    Ok(Sample {
        at: Timestamp::from_millisecond(row.get(0)?).unwrap_or(Timestamp::UNIX_EPOCH),
        hop: row.get(1)?,
        status: parse_status(&row.get::<_, String>(2)?),
        rtt_ms: row.get(3)?,
        jitter_ms: row.get(4)?,
        loss_pct: row.get(5)?,
        spread: Spread {
            rtt_min_ms: row.get(6)?,
            rtt_p10_ms: row.get(7)?,
            rtt_p25_ms: row.get(8)?,
            rtt_p75_ms: row.get(9)?,
            rtt_p90_ms: row.get(10)?,
            rtt_p95_ms: row.get(11)?,
            rtt_max_ms: row.get(12)?,
            sent: row.get(13)?,
        },
        span_s: None,
    })
}

/// Columns added in API 1.10, to databases made before it too. NULL in older rows.
const SPREAD_COLUMNS: [(&str, &str); 8] = [
    ("rtt_min_ms", "REAL"),
    ("rtt_p10_ms", "REAL"),
    ("rtt_p25_ms", "REAL"),
    ("rtt_p75_ms", "REAL"),
    ("rtt_p90_ms", "REAL"),
    ("rtt_p95_ms", "REAL"),
    ("rtt_max_ms", "REAL"),
    ("sent", "INTEGER"),
];

fn add_spread_columns(conn: &Connection) -> rusqlite::Result<()> {
    let have: Vec<String> = conn.prepare("SELECT name FROM pragma_table_info('samples')")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    for (name, kind) in SPREAD_COLUMNS {
        if !have.iter().any(|h| h == name) {
            conn.execute_batch(&format!("ALTER TABLE samples ADD COLUMN {name} {kind}"))?;
        }
    }
    Ok(())
}

fn status_str(s: Status) -> String {
    serde_json::to_value(s).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

fn parse_status(s: &str) -> Status {
    serde_json::from_value(serde_json::Value::String(s.into())).unwrap_or(Status::Pending)
}

/// Writes hub events to the store until the hub goes away. Hourly, it summarises the hours and
/// days that have closed and prunes to `retention`.
pub async fn follow(hub: Hub, store: Store, retention: Retention) {
    let mut events = hub.subscribe();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Event>();
    // SQLite is blocking; keep it on its own thread.
    let writer = tokio::task::spawn_blocking(move || {
        let mut last_prune: Option<std::time::Instant> = None;
        // A broken database fails every write; say so once, and again when it recovers.
        let mut failing = false;
        while let Some(event) = rx.blocking_recv() {
            let result = match &event {
                Event::Sample(s) => store.insert_sample(s).map_err(Into::into),
                Event::Speed(r) if r.state != SpeedState::Running => store.upsert_speed(r),
                Event::Incident(i) => store.upsert_incident(i),
                Event::Activity(a) => store.insert_activity(a),
                _ => Ok(()),
            };
            match result {
                Err(e) if !failing => {
                    failing = true;
                    tracing::error!("can't write history: {e}");
                }
                Err(e) => tracing::trace!("writing history: {e}"),
                Ok(()) if failing => {
                    failing = false;
                    tracing::info!("writing history again");
                }
                Ok(()) => {}
            }
            if last_prune.is_none_or(|t| t.elapsed() > Duration::from_secs(3600)) {
                last_prune = Some(std::time::Instant::now());
                let now = Timestamp::now();
                match store.roll_up(now) {
                    Ok(n) if n > 0 => tracing::debug!("wrote {n} history summaries"),
                    Ok(_) => {}
                    // Pruning now could delete samples that were never summarised.
                    Err(e) => {
                        tracing::warn!("summarising history: {e}");
                        continue;
                    }
                }
                match store.prune(now, &retention) {
                    Ok(n) if n > 0 => tracing::info!("pruned {n} history rows past retention"),
                    Ok(_) => {}
                    Err(e) => tracing::warn!("pruning history: {e}"),
                }
            }
        }
    });
    loop {
        match events.recv().await {
            Ok(event) => {
                if tx.send(event).is_err() {
                    break;
                }
            }
            Err(RecvError::Lagged(n)) => tracing::warn!("history writer fell behind; {n} events not saved"),
            Err(RecvError::Closed) => break,
        }
    }
    drop(tx);
    let _ = writer.await;
}

#[cfg(test)]
mod tests {
    use jiff::ToSpan;
    use wirewolf_core::model::{Confidence, Severity, Snapshot, Verdict};

    use super::*;

    fn incident(id: &str, started: Timestamp, ended: Option<Timestamp>) -> Incident {
        Incident {
            id: id.into(),
            started,
            ended,
            severity: Severity::Down,
            headline: "DNS is failing".into(),
            blame: Some("dns".into()),
            pattern: None,
            evidence: Snapshot {
                at: started,
                verdict: Verdict {
                    severity: Severity::Down,
                    headline: "DNS is failing".into(),
                    detail: String::new(),
                    blame: Some("dns".into()),
                    confidence: Confidence::High,
                    fix_hint: None,
                    method: String::new(),
                    bottom_line: None,
                    confidence_reason: None,
                    steps: vec![],
                    held_cycles: None,
                    pattern: None,
                },
                hops: vec![],
                open_incident: Some(id.into()),
                targets: vec![],
            },
        }
    }

    #[test]
    fn adds_spread_columns_to_an_old_database() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE samples (at_ms INTEGER NOT NULL, hop TEXT NOT NULL, status TEXT NOT NULL, rtt_ms REAL, jitter_ms REAL, loss_pct REAL); INSERT INTO samples VALUES (1000, 'gateway', 'pass', 2.0, NULL, 0.0);").unwrap();
        let store = Store::init(conn).unwrap();
        let spread = Spread { rtt_min_ms: Some(1.1), rtt_p95_ms: Some(64.0), rtt_max_ms: Some(180.0), sent: Some(20), ..Spread::default() };
        let at = Timestamp::from_millisecond(2000).unwrap();
        store.insert_sample(&Sample { at, hop: "gateway".into(), status: Status::Pass, rtt_ms: Some(2.4), jitter_ms: None, loss_pct: Some(0.0), spread, span_s: None }).unwrap();
        let history = store.load_at(Timestamp::UNIX_EPOCH, 10, at).unwrap();
        assert_eq!(history.samples[0].spread, Spread::default(), "old rows have no spread");
        assert_eq!(history.samples[1].spread, spread);
        // Opening it again doesn't add the columns twice.
        Store::init(store.conn).unwrap();
    }

    #[test]
    fn round_trips_and_closes_dangling_incidents() {
        let store = Store::in_memory().unwrap();
        let t0: Timestamp = "2026-10-23T10:00:00Z".parse().unwrap();
        for i in 0..3 {
            store
                .insert_sample(&Sample { at: t0 + (i * 30).seconds(), hop: "gateway".into(), status: Status::Warn, rtt_ms: Some(2.5), jitter_ms: None, loss_pct: Some(10.0), spread: Spread::default(), span_s: None })
                .unwrap();
        }
        store.upsert_incident(&incident("inc-1", t0, Some(t0 + 30.seconds()))).unwrap();
        store.upsert_incident(&incident("inc-2", t0 + 45.seconds(), None)).unwrap();
        let h = store.load(t0 - 1.hour(), 10).unwrap();
        assert_eq!(h.samples.len(), 3);
        assert_eq!(h.samples[0].status, Status::Warn);
        assert_eq!(h.samples[2].at, t0 + 60.seconds());
        assert_eq!(h.incidents.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["inc-1", "inc-2"]);
        assert_eq!(h.incidents[1].ended, Some(t0 + 60.seconds()));
        let entry = |id, at| Activity { id, at, kind: wirewolf_core::model::ActivityKind::Probe, message: "ICMP unavailable".into(), subject: None, actor: None };
        store.insert_activity(&entry(7, t0)).unwrap();
        store.insert_activity(&entry(8, t0 + 60.seconds())).unwrap();
        assert_eq!(store.load(t0 - 1.hour(), 10).unwrap().activity.iter().map(|a| a.id).collect::<Vec<_>>(), [7, 8]);
        // Pruning keeps recent rows.
        let keep = SignedDuration::from_secs(45);
        let keep = Retention { raw: keep, hourly: keep, daily: None, incident_detail: false };
        assert_eq!(store.prune(t0 + 90.seconds(), &keep).unwrap(), 4);
        let h = store.load(t0 - 1.hour(), 10).unwrap();
        assert_eq!((h.samples.len(), h.activity.len()), (1, 1));
    }

    #[test]
    fn a_short_restart_keeps_the_incident_open_and_a_long_one_closes_it() {
        let store = Store::in_memory().unwrap();
        let t0: Timestamp = "2026-10-23T10:00:00Z".parse().unwrap();
        store.insert_sample(&Sample { at: t0 + 60.seconds(), hop: "gateway".into(), status: Status::Fail, rtt_ms: None, jitter_ms: None, loss_pct: None, spread: Spread::default(), span_s: None }).unwrap();
        store.upsert_incident(&incident("inc-1", t0, None)).unwrap();
        let h = store.load_at(t0 - 1.hour(), 10, t0 + 5.minutes()).unwrap();
        assert_eq!(h.resumed, Some(("inc-1".into(), t0 + 60.seconds())));
        assert_eq!(h.incidents[0].ended, None);
        assert!(h.interrupted.is_empty());
        let h = store.load_at(t0 - 1.hour(), 10, t0 + 2.hours()).unwrap();
        assert_eq!(h.resumed, None);
        assert_eq!(h.incidents[0].ended, Some(t0 + 60.seconds()));
        assert_eq!(h.interrupted.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["inc-1"]);
    }

    #[test]
    fn the_instance_id_is_made_once() {
        let store = Store::in_memory().unwrap();
        let id = store.instance().unwrap();
        assert!(id.starts_with("ww-") && id.len() == 11, "{id}");
        assert_eq!(store.instance().unwrap(), id);
    }

    fn run(id: &str, started: Timestamp, state: SpeedState) -> SpeedRun {
        SpeedRun {
            id: id.into(),
            started,
            state,
            backend: "cloudflare".into(),
            server: None,
            down_mbps: Some(900.0),
            up_mbps: Some(40.0),
            idle_latency_ms: Some(8.0),
            loaded_latency_ms: Some(20.0),
            bloat: None,
            bytes_used: None,
            progress: None,
            error: None,
        }
    }

    #[test]
    fn load_window_and_limits_bound_what_comes_back() {
        let store = Store::in_memory().unwrap();
        let t0: Timestamp = "2026-10-01T00:00:00Z".parse().unwrap();
        // Ten days of one sample an hour, so the window matters.
        for h in 0..240 {
            store.insert_sample(&Sample { at: t0 + (h as i64).hours(), hop: "gateway".into(), status: Status::Pass, rtt_ms: Some(1.0), jitter_ms: None, loss_pct: Some(0.0), spread: Spread::default(), span_s: None }).unwrap();
        }
        for i in 0..6 {
            store.upsert_speed(&run(&format!("sp-{i}"), t0 + (i * 24).hours(), SpeedState::Complete)).unwrap();
            store.upsert_incident(&incident(&format!("inc-{i}"), t0 + (i * 24).hours(), Some(t0 + (i * 24 + 1).hours()))).unwrap();
        }
        let h = store.load(t0 + (9 * 24).hours(), 4).unwrap();
        assert_eq!(h.samples.len(), 24, "only the last day of samples");
        // The oldest kept sample is older than the window, so "monitoring since" isn't the window.
        assert_eq!(h.first_sample, Some(t0));
        // Latest N, in time order.
        assert_eq!(h.speed.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["sp-2", "sp-3", "sp-4", "sp-5"]);
        assert_eq!(h.incidents.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["inc-2", "inc-3", "inc-4", "inc-5"]);
    }

    #[test]
    fn running_speed_tests_are_not_restored_and_results_replace_them() {
        let store = Store::in_memory().unwrap();
        let t0: Timestamp = "2026-10-01T00:00:00Z".parse().unwrap();
        store.upsert_speed(&run("sp-1", t0, SpeedState::Running)).unwrap();
        assert!(store.load(t0 - 1.hour(), 10).unwrap().speed.is_empty(), "a run that never finished isn't history");
        store.upsert_speed(&run("sp-1", t0, SpeedState::Complete)).unwrap();
        store.upsert_speed(&run("sp-1", t0, SpeedState::Failed)).unwrap();
        let speed = store.load(t0 - 1.hour(), 10).unwrap().speed;
        assert_eq!(speed.len(), 1, "same id, one row");
        assert_eq!(speed[0].state, SpeedState::Failed);
    }

    #[test]
    fn pruning_spares_an_open_incident_however_old() {
        let store = Store::in_memory().unwrap();
        let t0: Timestamp = "2026-10-01T00:00:00Z".parse().unwrap();
        store.upsert_incident(&incident("old-closed", t0, Some(t0 + 1.hour()))).unwrap();
        store.upsert_incident(&incident("old-open", t0 + 1.hour(), None)).unwrap();
        store.upsert_speed(&run("old", t0, SpeedState::Complete)).unwrap();
        store.insert_sample(&Sample { at: t0 + (40 * 24).hours(), hop: "gateway".into(), status: Status::Pass, rtt_ms: Some(1.0), jitter_ms: None, loss_pct: None, spread: Spread::default(), span_s: None }).unwrap();
        let month = SignedDuration::from_hours(24 * 30);
        let keep = Retention { raw: month, hourly: month, daily: None, incident_detail: false };
        let pruned = store.prune(t0 + (40 * 24).hours(), &keep).unwrap();
        assert_eq!(pruned, 2, "the closed incident and the speed run");
        let h = store.load_at(t0 - 1.hour(), 10, t0 + (41 * 24).hours()).unwrap();
        assert_eq!(h.incidents.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["old-open"]);
        // Loading a day later closes it at the last sample, since nothing was watching in between.
        assert_eq!(h.incidents[0].ended, Some(t0 + (40 * 24).hours()));
        assert_eq!(h.samples.len(), 1);
    }

    #[test]
    fn reopening_a_file_keeps_its_history() {
        let dir = std::env::temp_dir().join(format!("wirewolf-store-test-{}", std::process::id()));
        let path = dir.join("nested").join("wirewolf.db");
        let t0: Timestamp = "2026-10-01T00:00:00Z".parse().unwrap();
        {
            let store = Store::open(&path).unwrap();
            store.insert_sample(&Sample { at: t0, hop: "dns".into(), status: Status::Fail, rtt_ms: None, jitter_ms: None, loss_pct: Some(100.0), spread: Spread::default(), span_s: None }).unwrap();
        }
        let store = Store::open(&path).unwrap();
        let h = store.load(t0 - 1.hour(), 10).unwrap();
        assert_eq!((h.samples.len(), h.samples[0].status), (1, Status::Fail));
        drop(store);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn sample(at: Timestamp, hop: &str, rtt_ms: Option<f64>, status: Status) -> Sample {
        Sample { at, hop: hop.into(), status, rtt_ms, jitter_ms: None, loss_pct: Some(if rtt_ms.is_some() { 0.0 } else { 100.0 }), spread: Spread::default(), span_s: None }
    }

    fn utc_store() -> Store {
        let mut store = Store::in_memory().unwrap();
        store.tz = TimeZone::UTC;
        store
    }

    #[test]
    fn histogram_bins_double() {
        assert_eq!([0.1, 0.3, 0.6, 1.0, 1.9, 2.0, 40.0, 9_000.0].map(hist_bin), [0, 1, 2, 3, 3, 4, 8, 15]);
    }

    #[test]
    fn closed_hours_and_days_are_summarised_once() {
        let store = utc_store();
        let t0: Timestamp = "2026-10-01T00:00:00Z".parse().unwrap();
        // Two days of a sample every 10 minutes, with one bad hour on the first day.
        for m in (0..2 * 24 * 60).step_by(10) {
            let at = t0 + (m as i64).minutes();
            let bad = (600..660).contains(&m);
            store.insert_sample(&sample(at, "gateway", Some(if bad { 100.0 } else { 2.0 }), if bad { Status::Warn } else { Status::Pass })).unwrap();
            store.insert_sample(&sample(at, "dns", (m != 610).then_some(10.0), if m == 610 { Status::Fail } else { Status::Pass })).unwrap();
        }
        // Halfway through the second day: 36 closed hours and one closed day, for two hops.
        let now = t0 + 36.hours() + 5.minutes();
        assert_eq!(store.roll_up(now).unwrap(), 2 * 36 + 2);
        assert_eq!(store.roll_up(now).unwrap(), 0, "nothing new has closed");

        let hours = store.rollups(Tier::Hour, Some("gateway"), t0, now).unwrap();
        assert_eq!(hours.len(), 36);
        let bad = &hours[10];
        assert_eq!((bad.samples, bad.rtt_avg, bad.worst), (6, Some(100.0), Status::Warn));
        let dns = &store.rollups(Tier::Hour, Some("dns"), t0 + 10.hours(), t0 + 11.hours()).unwrap()[0];
        assert_eq!((dns.samples, dns.answered, dns.worst), (6, 5, Status::Fail));
        assert!((dns.loss_pct.unwrap() - 100.0 / 6.0).abs() < 1e-9);

        let day = &store.rollups(Tier::Day, Some("gateway"), t0, now).unwrap()[0];
        assert_eq!((day.samples, day.rtt_min, day.rtt_p50, day.rtt_p95, day.rtt_max), (144, Some(2.0), Some(2.0), Some(2.0), Some(100.0)), "6 bad samples of 144 are under 5%");
        assert_eq!(day.hist.iter().sum::<u32>(), 144);
        assert_eq!((day.hist[hist_bin(2.0)], day.hist[hist_bin(100.0)]), (138, 6));

        // The rest of the second day closes later.
        assert_eq!(store.roll_up(t0 + 48.hours()).unwrap(), 2 * 12 + 2);
    }

    #[test]
    fn days_follow_the_local_calendar() {
        let mut store = Store::in_memory().unwrap();
        store.tz = TimeZone::get("America/Los_Angeles").unwrap();
        // Clocks go back on 1 November 2026, so that day is 25 hours long.
        let start: Timestamp = "2026-11-01T07:00:00Z".parse().unwrap();
        for h in 0..25 {
            store.insert_sample(&sample(start + (h as i64).hours(), "gateway", Some(1.0), Status::Pass)).unwrap();
        }
        store.roll_up(start + 26.hours()).unwrap();
        let days = store.rollups(Tier::Day, None, start, start + 26.hours()).unwrap();
        assert_eq!(days.iter().map(|d| d.samples).collect::<Vec<_>>(), [25]);
    }

    #[test]
    fn tiers_are_pruned_separately_and_incidents_keep_their_detail() {
        let store = utc_store();
        let t0: Timestamp = "2026-01-01T00:00:00Z".parse().unwrap();
        // A sample every hour for 100 days, and an incident on day 30.
        for h in 0..100 * 24 {
            store.insert_sample(&sample(t0 + (h as i64).hours(), "gateway", Some(1.0), Status::Pass)).unwrap();
        }
        let inc = t0 + (30 * 24).hours();
        store.upsert_incident(&incident("inc-1", inc, Some(inc + 30.minutes()))).unwrap();
        let now = t0 + (100 * 24).hours();
        store.roll_up(now).unwrap();
        let days = |n: i64| SignedDuration::from_hours(24 * n);
        let keep = Retention { raw: days(62), hourly: days(80), daily: None, incident_detail: true };
        store.prune(now, &keep).unwrap();

        let raw = store.samples(None, t0, now).unwrap();
        // The last 62 days, plus an hour either side of the incident (inclusive of both ends).
        assert_eq!(raw.len(), 62 * 24 + 3);
        assert_eq!(raw[0].at, inc - 1.hour());
        assert_eq!(store.rollups(Tier::Hour, None, t0, now).unwrap().len(), 80 * 24);
        assert_eq!(store.rollups(Tier::Day, None, t0, now).unwrap().len(), 100, "kept forever");
        assert_eq!(store.load_at(t0, 10, now).unwrap().incidents.len(), 1);

        // Past the hourly tier, the incident and its samples go too.
        store.prune(now + days(80), &keep).unwrap();
        assert!(store.samples(None, t0, inc + 2.hours()).unwrap().is_empty());
        assert!(store.load_at(t0, 10, now + days(80)).unwrap().incidents.is_empty());

        let off = Retention { incident_detail: false, daily: Some(days(90)), ..keep };
        assert_eq!(off, Retention::from_config(&Storage { retention: wirewolf_core::config::Dur::secs(62 * 86400), hourly_retention: wirewolf_core::config::Dur::secs(80 * 86400), daily_retention: wirewolf_core::config::Dur::secs(90 * 86400), incident_detail: false, ..Storage::default() }).unwrap());
    }

    #[test]
    fn retention_tiers_never_shrink_below_the_one_before() {
        let d = |n: u64| wirewolf_core::config::Dur::secs(n * 86400);
        let r = Retention::from_config(&Storage { retention: d(62), hourly_retention: d(7), daily_retention: d(30), ..Storage::default() }).unwrap();
        assert_eq!((r.hourly, r.daily), (SignedDuration::from_hours(62 * 24), Some(SignedDuration::from_hours(62 * 24))));
        assert_eq!(Retention::from_config(&Storage::default()).unwrap().daily, None);
    }

    #[test]
    fn summaries_use_each_bursts_spread_and_weight_loss_by_probes_sent() {
        let t0: Timestamp = "2026-10-01T00:00:00Z".parse().unwrap();
        let burst = |rtt: f64, min: f64, max: f64, sent: u16, loss: f64| Sample {
            loss_pct: Some(loss),
            jitter_ms: Some(1.0),
            spread: Spread { rtt_min_ms: Some(min), rtt_max_ms: Some(max), sent: Some(sent), ..Spread::default() },
            ..sample(t0, "isp", Some(rtt), Status::Pass)
        };
        // One of five probes lost in a short burst, nothing lost in a long one.
        let r = Rollup::of(t0, "isp".into(), &[burst(10.0, 8.0, 40.0, 5, 20.0), burst(12.0, 9.0, 15.0, 20, 0.0)]);
        assert_eq!((r.rtt_avg, r.rtt_min, r.rtt_max, r.sent), (Some(11.0), Some(8.0), Some(40.0), Some(25)));
        assert_eq!(r.loss_pct, Some(4.0), "1 lost of 25 sent, not the mean of 20% and 0%");
        // Older samples without a spread fall back to the medians and a plain mean.
        let old = Rollup::of(t0, "isp".into(), &[sample(t0, "isp", Some(10.0), Status::Pass), sample(t0, "isp", None, Status::Fail)]);
        assert_eq!((old.rtt_min, old.rtt_max, old.loss_pct, old.sent), (Some(10.0), Some(10.0), Some(50.0), None));

        let s = r.to_sample(SignedDuration::from_hours(1));
        assert_eq!((s.at, s.rtt_ms, s.spread.rtt_max_ms, s.spread.rtt_p95_ms, s.span_s), (t0, Some(11.0), Some(40.0), Some(12.0), Some(3600)));
    }

    #[test]
    fn summaries_in_an_old_layout_are_written_again() {
        let dir = std::env::temp_dir().join(format!("wirewolf-rollups-test-{}", std::process::id()));
        let path = dir.join("wirewolf.db");
        let t0: Timestamp = "2026-10-01T00:00:00Z".parse().unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE rollups (tier TEXT, start_ms INTEGER, hop TEXT, PRIMARY KEY (tier, start_ms, hop)) WITHOUT ROWID; INSERT INTO rollups VALUES ('hour', 0, 'gateway');").unwrap();
        }
        let store = Store::open(&path).unwrap();
        store.insert_sample(&sample(t0, "gateway", Some(1.0), Status::Pass)).unwrap();
        assert_eq!(store.roll_up(t0 + 2.hours()).unwrap(), 1);
        drop(store);
        // Opening it again keeps them.
        let store = Store::open(&path).unwrap();
        assert_eq!(store.rollups(Tier::Hour, None, t0, t0 + 1.hours()).unwrap().len(), 1);
        drop(store);
        let _ = std::fs::remove_dir_all(dir);
    }
}
