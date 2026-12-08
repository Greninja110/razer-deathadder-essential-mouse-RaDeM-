//! Local usage statistics (mouse only). In-memory [`Collector`] counts events into hourly
//! buckets keyed by (hour, profile, app); [`StatsStore`] keeps them in SQLite.
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::Mutex;

const HOUR_MS: u64 = 3_600_000;
const ACTIVE_WINDOW_MS: u64 = 60_000;
const PEAK: &str = "peakCps";

/// One stored counter.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    /// Unix hour (UTC).
    pub hour: u64,
    pub profile: String,
    /// Executable name, or "" when unknown / per-app is off.
    pub app: String,
    pub metric: String,
    pub key: String,
    pub value: f64,
}

/// What the mouse is doing right now (for attributing counts).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Context {
    pub profile: String,
    pub app: Option<String>,
    pub dpi: u16,
    pub stage: Option<usize>,
}

type BucketKey = (u64, String, String, String, String);

pub struct Collector {
    enabled: bool,
    per_app: bool,
    ctx: Context,
    counts: HashMap<BucketKey, f64>,
    last_input: Option<u64>,
    minutes: HashSet<u64>,
    recent_clicks: VecDeque<u64>,
}

impl Collector {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            per_app: true,
            ctx: Context {
                dpi: 800,
                ..Default::default()
            },
            counts: HashMap::new(),
            last_input: None,
            minutes: HashSet::new(),
            recent_clicks: VecDeque::new(),
        }
    }

    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
    }
    pub fn set_per_app(&mut self, on: bool) {
        self.per_app = on;
    }
    pub fn set_context(&mut self, ctx: Context) {
        self.ctx = ctx;
    }
    pub fn context(&self) -> &Context {
        &self.ctx
    }

    fn add(&mut self, t: u64, metric: &str, key: &str, v: f64) {
        if !self.enabled {
            return;
        }
        let app = if self.per_app {
            self.ctx.app.clone().unwrap_or_default()
        } else {
            String::new()
        };
        let k = (
            t / HOUR_MS,
            self.ctx.profile.clone(),
            app,
            metric.to_string(),
            key.to_string(),
        );
        let e = self.counts.entry(k).or_insert(0.0);
        if metric == PEAK {
            *e = e.max(v);
        } else {
            *e += v;
        }
    }

    fn input(&mut self, t: u64) {
        self.last_input = Some(t);
        let minute = t / 60_000;
        if self.enabled && self.minutes.insert(minute) {
            self.add(t, "activeMinutes", "", 1.0);
            // Keep the set small.
            if self.minutes.len() > 180 {
                self.minutes.retain(|m| *m + 120 > minute);
            }
        }
    }

    /// A physical button press (`left`, `right`, `middle`, `back`, `forward`).
    pub fn click(&mut self, button: &str, t: u64) {
        self.input(t);
        self.add(t, "click", button, 1.0);
        self.recent_clicks.push_back(t);
        while self.recent_clicks.front().is_some_and(|&f| f + 1000 <= t) {
            self.recent_clicks.pop_front();
        }
        let n = self.recent_clicks.len() as f64;
        self.add(t, PEAK, "", n);
    }

    pub fn wheel(&mut self, up: bool, notches: u32, t: u64) {
        self.input(t);
        self.add(t, "wheel", if up { "up" } else { "down" }, notches as f64);
    }

    /// Sensor counts since the last report.
    pub fn movement(&mut self, dx: i32, dy: i32, t: u64) {
        self.input(t);
        let counts = ((dx as f64).powi(2) + (dy as f64).powi(2)).sqrt();
        let dpi = self.ctx.dpi.max(1) as f64;
        self.add(t, "distance", "", counts / dpi * 0.0254);
    }

    pub fn remap(&mut self, button: &str, t: u64) {
        self.add(t, "remap", button, 1.0);
    }

    pub fn macro_run(&mut self, id: &str, t: u64) {
        self.add(t, "macro", id, 1.0);
    }

    /// Call once a second: counts time in the current stage/profile while the mouse is in use.
    pub fn tick(&mut self, t: u64) {
        if self
            .last_input
            .is_some_and(|l| t.saturating_sub(l) <= ACTIVE_WINDOW_MS)
        {
            if let Some(s) = self.ctx.stage {
                self.add(t, "stageSecs", &s.to_string(), 1.0);
            }
            self.add(t, "profileSecs", "", 1.0);
        }
    }

    /// Removes and returns all counted rows.
    pub fn take(&mut self) -> Vec<Row> {
        let mut rows: Vec<Row> = self
            .counts
            .drain()
            .map(|((hour, profile, app, metric, key), value)| Row {
                hour,
                profile,
                app,
                metric,
                key,
                value,
            })
            .collect();
        rows.sort_by(|a, b| (a.hour, &a.metric, &a.key).cmp(&(b.hour, &b.metric, &b.key)));
        rows
    }

    /// Rows not yet taken (for live totals), without draining.
    pub fn peek(&self) -> Vec<Row> {
        self.counts
            .iter()
            .map(|((hour, profile, app, metric, key), value)| Row {
                hour: *hour,
                profile: profile.clone(),
                app: app.clone(),
                metric: metric.clone(),
                key: key.clone(),
                value: *value,
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupBy {
    Hour,
    Day,
    Week,
    Month,
    App,
    Profile,
    Button,
    Stage,
}

/// One aggregated result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QueryRow {
    pub group: String,
    pub metric: String,
    pub key: String,
    pub value: f64,
}

#[derive(Debug, thiserror::Error)]
pub enum StatsError {
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
}

pub struct StatsStore {
    db: Mutex<rusqlite::Connection>,
}

/// (year, month, day) from days since 1970-01-01 (proleptic Gregorian).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Local day number for a UTC hour and a time-zone offset in minutes.
fn local_day(hour: u64, tz_minutes: i32) -> i64 {
    (hour as i64 * 60 + tz_minutes as i64).div_euclid(1440)
}

fn ymd(day: i64) -> String {
    let (y, m, d) = civil(day);
    format!("{y:04}-{m:02}-{d:02}")
}

impl StatsStore {
    pub fn open(path: &Path) -> Result<Self, StatsError> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let db = rusqlite::Connection::open(path)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS buckets (
               hour INTEGER NOT NULL, profile TEXT NOT NULL, app TEXT NOT NULL,
               metric TEXT NOT NULL, key TEXT NOT NULL, value REAL NOT NULL,
               PRIMARY KEY (hour, profile, app, metric, key)
             );",
        )?;
        Ok(Self { db: Mutex::new(db) })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, rusqlite::Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Adds rows (sums; `peakCps` keeps the maximum).
    pub fn add(&self, rows: &[Row]) -> Result<(), StatsError> {
        if rows.is_empty() {
            return Ok(());
        }
        let mut db = self.conn();
        let tx = db.transaction()?;
        {
            let mut st = tx.prepare_cached(
                "INSERT INTO buckets (hour, profile, app, metric, key, value) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (hour, profile, app, metric, key) DO UPDATE SET value =
                   CASE WHEN metric = 'peakCps' THEN max(value, excluded.value) ELSE value + excluded.value END",
            )?;
            for r in rows {
                st.execute(rusqlite::params![
                    r.hour as i64,
                    r.profile,
                    r.app,
                    r.metric,
                    r.key,
                    r.value
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Raw rows with `from_hour <= hour <= to_hour`.
    pub fn rows(&self, from_hour: u64, to_hour: u64) -> Result<Vec<Row>, StatsError> {
        let db = self.conn();
        let mut st = db.prepare_cached(
            "SELECT hour, profile, app, metric, key, value FROM buckets WHERE hour >= ?1 AND hour <= ?2 ORDER BY hour",
        )?;
        let to = to_hour.min(i64::MAX as u64) as i64;
        let rows = st
            .query_map(rusqlite::params![from_hour as i64, to], |r| {
                Ok(Row {
                    hour: r.get::<_, i64>(0)? as u64,
                    profile: r.get(1)?,
                    app: r.get(2)?,
                    metric: r.get(3)?,
                    key: r.get(4)?,
                    value: r.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Aggregated counters between two UTC hours, grouped. `tz_minutes` = local offset from UTC.
    pub fn query(
        &self,
        from_hour: u64,
        to_hour: u64,
        by: GroupBy,
        tz_minutes: i32,
    ) -> Result<Vec<QueryRow>, StatsError> {
        Ok(aggregate(&self.rows(from_hour, to_hour)?, by, tz_minutes))
    }

    /// Totals for today, the last 7 days and all time.
    pub fn summary(&self, now_ms: u64, tz_minutes: i32) -> Result<Value, StatsError> {
        Ok(summarize(&self.rows(0, u64::MAX)?, now_ms, tz_minutes))
    }

    pub fn export_csv(&self) -> Result<String, StatsError> {
        let mut s = String::from("hour,profile,app,metric,key,value\n");
        for r in self.rows(0, u64::MAX)? {
            let esc = |v: &str| {
                if v.contains([',', '"', '\n']) {
                    format!("\"{}\"", v.replace('"', "\"\""))
                } else {
                    v.to_string()
                }
            };
            s.push_str(&format!(
                "{},{},{},{},{},{}\n",
                r.hour,
                esc(&r.profile),
                esc(&r.app),
                r.metric,
                esc(&r.key),
                r.value
            ));
        }
        Ok(s)
    }

    pub fn export_json(&self) -> Result<Value, StatsError> {
        Ok(serde_json::to_value(self.rows(0, u64::MAX)?).unwrap_or(Value::Null))
    }

    /// Deletes all history.
    pub fn clear(&self) -> Result<(), StatsError> {
        self.conn().execute("DELETE FROM buckets", [])?;
        Ok(())
    }
}

/// Groups rows (sum, max for peaks).
pub fn aggregate(rows: &[Row], by: GroupBy, tz: i32) -> Vec<QueryRow> {
    let mut acc: BTreeMap<(String, String, String), f64> = BTreeMap::new();
    for r in rows {
        let group = match by {
            GroupBy::Hour => r.hour.to_string(),
            GroupBy::Day => ymd(local_day(r.hour, tz)),
            GroupBy::Week => {
                let d = local_day(r.hour, tz);
                // 1970-01-01 was a Thursday; weeks start on Monday.
                ymd(d - (d + 3).rem_euclid(7))
            }
            GroupBy::Month => ymd(local_day(r.hour, tz))[..7].to_string(),
            GroupBy::App => r.app.clone(),
            GroupBy::Profile => r.profile.clone(),
            GroupBy::Button => {
                if r.metric != "click" {
                    continue;
                }
                r.key.clone()
            }
            GroupBy::Stage => {
                if r.metric != "stageSecs" {
                    continue;
                }
                r.key.clone()
            }
        };
        let e = acc
            .entry((group, r.metric.clone(), r.key.clone()))
            .or_insert(0.0);
        if r.metric == PEAK {
            *e = e.max(r.value);
        } else {
            *e += r.value;
        }
    }
    acc.into_iter()
        .map(|((group, metric, key), value)| QueryRow {
            group,
            metric,
            key,
            value,
        })
        .collect()
}

/// Today / last 7 days / all-time totals.
pub fn summarize(rows: &[Row], now_ms: u64, tz: i32) -> Value {
    let today = local_day(now_ms / HOUR_MS, tz);
    let totals = |pred: &dyn Fn(&Row) -> bool| {
        let (mut clicks, mut wheel, mut dist, mut active, mut peak) = (0.0, 0.0, 0.0, 0.0, 0.0f64);
        for r in rows.iter().filter(|r| pred(r)) {
            match r.metric.as_str() {
                "click" => clicks += r.value,
                "wheel" => wheel += r.value,
                "distance" => dist += r.value,
                "activeMinutes" => active += r.value,
                PEAK => peak = peak.max(r.value),
                _ => {}
            }
        }
        json!({ "clicks": clicks, "wheelSteps": wheel, "distanceM": dist, "activeMinutes": active, "peakCps": peak })
    };
    json!({
        "today": totals(&|r| local_day(r.hour, tz) == today),
        "week": totals(&|r| local_day(r.hour, tz) > today - 7),
        "allTime": totals(&|_| true),
    })
}

/// Collector + store, shared between the input side and the API.
pub struct StatsService {
    collector: Mutex<Collector>,
    store: StatsStore,
}

impl StatsService {
    pub fn new(store: StatsStore, enabled: bool) -> Self {
        Self {
            collector: Mutex::new(Collector::new(enabled)),
            store,
        }
    }

    /// Runs `f` with the collector (keep it short: called from input threads).
    pub fn with<T>(&self, f: impl FnOnce(&mut Collector) -> T) -> T {
        f(&mut self.collector.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Writes pending counters to the database.
    pub fn flush(&self) -> Result<(), StatsError> {
        let rows = self.with(|c| c.take());
        self.store.add(&rows)
    }

    pub fn query(
        &self,
        from_ms: u64,
        to_ms: u64,
        by: GroupBy,
        tz: i32,
    ) -> Result<Vec<QueryRow>, StatsError> {
        self.flush()?;
        self.store.query(from_ms / HOUR_MS, to_ms / HOUR_MS, by, tz)
    }

    pub fn summary(&self, now_ms: u64, tz: i32) -> Result<Value, StatsError> {
        self.flush()?;
        self.store.summary(now_ms, tz)
    }

    pub fn export_csv(&self) -> Result<String, StatsError> {
        self.flush()?;
        self.store.export_csv()
    }

    pub fn export_json(&self) -> Result<Value, StatsError> {
        self.flush()?;
        self.store.export_json()
    }

    pub fn clear(&self) -> Result<(), StatsError> {
        self.with(|c| c.take());
        self.store.clear()
    }

    /// Clicks in the last second and distance today (for the live `stats.tick` event).
    pub fn live(&self, now_ms: u64, tz: i32) -> Value {
        let pending = self.with(|c| c.peek());
        let today = local_day(now_ms / HOUR_MS, tz);
        let stored = self
            .store
            .rows((now_ms / HOUR_MS).saturating_sub(26), u64::MAX)
            .unwrap_or_default();
        let dist: f64 = stored
            .iter()
            .chain(pending.iter())
            .filter(|r| r.metric == "distance" && local_day(r.hour, tz) == today)
            .map(|r| r.value)
            .sum();
        let clicks: f64 = stored
            .iter()
            .chain(pending.iter())
            .filter(|r| r.metric == "click" && local_day(r.hour, tz) == today)
            .map(|r| r.value)
            .sum();
        json!({ "type": "stats.tick", "distanceTodayM": dist, "clicksToday": clicks })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn calendar() {
        assert_eq!(super::ymd(0), "1970-01-01");
        assert_eq!(super::ymd(20_430), "2025-12-08");
        assert_eq!(super::ymd(11_016), "2000-02-29");
    }
}
