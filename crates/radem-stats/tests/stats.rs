//! Seam S6: counting, hourly bucketing, storage and queries.
use radem_stats::{Collector, Context, GroupBy, StatsStore};

const H: u64 = 3_600_000; // one hour in ms
const T0: u64 = 1_765_000_000_000 / H * H; // an hour boundary

fn ctx(profile: &str, app: Option<&str>) -> Context {
    Context {
        profile: profile.into(),
        app: app.map(Into::into),
        dpi: 800,
        stage: Some(1),
    }
}

#[test]
fn counts_clicks_wheel_distance_and_peaks() {
    let mut c = Collector::new(true);
    c.set_context(ctx("work", Some("code.exe")));
    for i in 0..5 {
        c.click("left", T0 + i * 100); // 5 clicks within one second
    }
    c.click("right", T0 + 2_000);
    c.wheel(true, 3, T0 + 2_000);
    c.wheel(false, 1, T0 + 2_000);
    c.movement(800, 0, T0 + 2_000); // 800 counts at 800 DPI = 1 inch = 0.0254 m
    c.remap("back", T0);
    c.macro_run("hi", T0);
    let rows = c.take();
    let get = |metric: &str, key: &str| {
        rows.iter()
            .find(|r| r.metric == metric && r.key == key)
            .map(|r| r.value)
    };
    assert_eq!(get("click", "left"), Some(5.0));
    assert_eq!(get("click", "right"), Some(1.0));
    assert_eq!(get("wheel", "up"), Some(3.0));
    assert_eq!(get("wheel", "down"), Some(1.0));
    assert!((get("distance", "").unwrap() - 0.0254).abs() < 1e-9);
    assert_eq!(get("peakCps", ""), Some(5.0));
    assert_eq!(get("remap", "back"), Some(1.0));
    assert_eq!(get("macro", "hi"), Some(1.0));
    assert!(rows
        .iter()
        .all(|r| r.hour == T0 / H && r.profile == "work" && r.app == "code.exe"));
    assert!(c.take().is_empty(), "take drains");
}

#[test]
fn active_time_and_stage_time_while_in_use() {
    let mut c = Collector::new(true);
    c.set_context(ctx("work", None));
    c.click("left", T0);
    for s in 1..=90 {
        c.tick(T0 + s * 1000); // 90 seconds of ticks; input only at the start
    }
    let rows = c.take();
    let get = |metric: &str, key: &str| {
        rows.iter()
            .find(|r| r.metric == metric && r.key == key)
            .map(|r| r.value)
            .unwrap_or(0.0)
    };
    // Counted as "in use" for 60 s after the last input.
    assert_eq!(get("stageSecs", "1"), 60.0);
    assert_eq!(get("profileSecs", ""), 60.0);
    assert_eq!(
        get("activeMinutes", ""),
        1.0,
        "minute buckets with any input"
    );
    assert_eq!(rows[0].app, "", "no app context");
}

#[test]
fn per_app_can_be_turned_off_and_stats_disabled() {
    let mut c = Collector::new(true);
    c.set_per_app(false);
    c.set_context(ctx("work", Some("game.exe")));
    c.click("left", T0);
    assert_eq!(c.take()[0].app, "");
    c.set_enabled(false);
    c.click("left", T0);
    assert!(c.take().is_empty());
}

#[test]
fn hour_boundaries_split_buckets() {
    let mut c = Collector::new(true);
    c.set_context(ctx("work", None));
    c.click("left", T0 + H - 1);
    c.click("left", T0 + H);
    let rows = c.take();
    let clicks: Vec<_> = rows.iter().filter(|r| r.metric == "click").collect();
    assert_eq!(clicks.len(), 2);
    assert_eq!(clicks[1].hour, clicks[0].hour + 1);
}

#[test]
fn store_accumulates_and_queries() {
    let dir = tempdir();
    let store = StatsStore::open(&dir.join("stats.db")).unwrap();
    let mut c = Collector::new(true);
    c.set_context(ctx("work", Some("a.exe")));
    c.click("left", T0);
    c.click("left", T0 + 10);
    store.add(&c.take()).unwrap();
    c.set_context(ctx("game", Some("b.exe")));
    c.click("left", T0 + 25 * H); // next day
    c.click("right", T0 + 25 * H);
    store.add(&c.take()).unwrap();
    // Adding again accumulates
    c.click("left", T0 + 25 * H);
    store.add(&c.take()).unwrap();

    let all = store.query(0, u64::MAX, GroupBy::Profile, 0).unwrap();
    let find = |g: &str, m: &str, k: &str| {
        all.iter()
            .find(|r| r.group == g && r.metric == m && r.key == k)
            .map(|r| r.value)
    };
    assert_eq!(find("work", "click", "left"), Some(2.0));
    assert_eq!(find("game", "click", "left"), Some(2.0));
    let by_day = store.query(0, u64::MAX, GroupBy::Day, 0).unwrap();
    let days: std::collections::BTreeSet<_> = by_day.iter().map(|r| r.group.clone()).collect();
    assert_eq!(days.len(), 2);
    let by_app = store.query(T0 / H + 24, u64::MAX, GroupBy::App, 0).unwrap();
    assert!(by_app.iter().all(|r| r.group == "b.exe"));

    let s = store.summary(T0 + 25 * H + 5, 0).unwrap();
    assert_eq!(s["today"]["clicks"], 3.0);
    assert_eq!(s["allTime"]["clicks"], 5.0);

    let csv = store.export_csv().unwrap();
    assert!(csv.starts_with("hour,profile,app,metric,key,value\n"));
    assert_eq!(
        csv.lines().filter(|l| l.contains(",click,")).count(),
        3,
        "accumulated into existing rows"
    );
    store.clear().unwrap();
    assert!(store
        .query(0, u64::MAX, GroupBy::Profile, 0)
        .unwrap()
        .is_empty());
}

#[test]
fn peak_is_a_maximum_not_a_sum() {
    let dir = tempdir();
    let store = StatsStore::open(&dir.join("s.db")).unwrap();
    let mut c = Collector::new(true);
    c.set_context(ctx("w", None));
    for i in 0..4 {
        c.click("left", T0 + i);
    }
    store.add(&c.take()).unwrap();
    c.click("left", T0 + 5000);
    c.click("left", T0 + 5001);
    store.add(&c.take()).unwrap();
    let r = store.query(0, u64::MAX, GroupBy::Profile, 0).unwrap();
    assert_eq!(r.iter().find(|r| r.metric == "peakCps").unwrap().value, 4.0);
}

fn tempdir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "radem-stats-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
