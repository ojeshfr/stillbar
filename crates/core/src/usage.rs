//! How much of an AI plan is used up, read from what the tools leave on this PC.
use crate::config::{Ai, Number, Seat};
use crate::date::{Date, DAY};
use serde_json::Value;
use std::collections::HashMap;
use std::hash::Hash;

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// What is limited, when it is not simply everything: a model, a feature.
    pub label: String,
    /// Per cent.
    pub used: f32,
    /// Unix seconds; 0 when nobody said.
    pub resets_at: i64,
    pub length: i64,
}

/// One account somewhere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// Stays the same from one reading to the next, whoever did the reading.
    pub id: String,
    pub name: String,
    /// Whose service it is; may be the same as the name.
    pub maker: String,
    pub windows: Vec<Window>,
    /// When the numbers were written, Unix seconds.
    pub seen: i64,
    /// How often a limit can still be reset by hand.
    pub spare: u32,
}

/// Something worth telling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    NearlyOut,
    Fresh,
}
const NEARLY: f32 = 90.0;

/// What the next reading of a limit is held against.
#[derive(Clone, Debug, PartialEq)]
pub enum Baseline {
    /// Only ever seen past its reset, so no number is known.
    Expired,
    /// The last reading that still held when it was looked at.
    Read(Window),
}

/// Takes in one look at a limit and says what is worth telling. A reading past its reset says
/// nothing and never replaces an earlier baseline.
pub fn look<K: Eq + Hash>(seen: &mut HashMap<K, Baseline>, key: K, is: &Window, now: i64) -> Option<Turn> {
    if is.expired(now) {
        seen.entry(key).or_insert(Baseline::Expired);
        return None;
    }
    match seen.insert(key, Baseline::Read(is.clone()))? {
        // The first number known for it: running out is still worth telling, being back is not.
        Baseline::Expired => (is.used >= NEARLY).then_some(Turn::NearlyOut),
        Baseline::Read(was) => news(&was, is, now),
    }
}

/// What a new reading says after an earlier one of the same limit.
fn news(was: &Window, is: &Window, now: i64) -> Option<Turn> {
    // Past the earlier reset this is another period, which can run out all over again.
    if was.expired(now) && is.used >= NEARLY {
        return Some(Turn::NearlyOut);
    }
    turn(was.used, is.used)
}

/// What happened between two readings of the same limit, in per cent.
pub fn turn(was: f32, is: f32) -> Option<Turn> {
    match (was >= NEARLY, is >= NEARLY) {
        (false, true) => Some(Turn::NearlyOut),
        (true, false) if is < was / 2.0 => Some(Turn::Fresh),
        _ => None,
    }
}

impl Window {
    /// Its reset has come since it was read. How much is used by now is not known until it is read
    /// again: time going by says nothing about what was used since.
    pub fn expired(&self, now: i64) -> bool {
        self.resets_at > 0 && now >= self.resets_at
    }
    /// How much of its time has gone by, 0–1.
    pub fn gone(&self, now: i64) -> Option<f32> {
        let left = self.resets_at - now;
        (self.length > 0 && left > 0 && left <= self.length).then_some(1.0 - left as f32 / self.length as f32)
    }
    /// In how many seconds it will be used up, if things go on like this and that is before the reset.
    pub fn runs_out(&self, now: i64) -> Option<i64> {
        let left = self.resets_at - now;
        let gone = self.length - left;
        // The first moments of a window say little about the rest.
        if left <= 0 || gone <= self.length / 20 || self.used <= 1.0 {
            return None;
        }
        let empty = ((100.0 - self.used) * gone as f32 / self.used) as i64;
        (empty < left).then_some(empty.max(0))
    }
}

impl Plan {
    /// The one number that stands for the whole plan. `None` if the plan does not say what was asked
    /// for, or that reading is past its reset: another period never stands in for it.
    pub fn main(&self, which: Number, now: i64) -> Option<Window> {
        // A limit on everything says more than one on a single model.
        let whole: Vec<_> = self.windows.iter().filter(|w| w.label.is_empty()).collect();
        let from = if whole.is_empty() { self.windows.iter().collect() } else { whole };
        let from = from.into_iter().filter(|w| !w.expired(now));
        let found = match which {
            Number::Fullest => from.filter(|w| !w.expired(now)).max_by(|a, b| a.used.total_cmp(&b.used)),
            // The same spans the panel calls a session and a week. Of no known length is neither.
            // For equally preferred, equally fresh windows, show the most constrained one.
            Number::Session => from.filter(|w| w.length > 0 && w.length < 2 * DAY).min_by(|a, b| {
                (a.length, a.expired(now)).cmp(&(b.length, b.expired(now))).then_with(|| b.used.total_cmp(&a.used))
            }),
            Number::Week => from.filter(|w| (2 * DAY..11 * DAY).contains(&w.length)).min_by(|a, b| {
                ((a.length - 7 * DAY).abs(), a.expired(now))
                    .cmp(&((b.length - 7 * DAY).abs(), b.expired(now)))
                    .then_with(|| b.used.total_cmp(&a.used))
            }),
        };
        found.filter(|w| !w.expired(now)).cloned()
    }
}

/// Where each account is shown. Unless told otherwise, the first account of each of the first three
/// services is on the bar.
pub fn seats(cfg: &Ai, plans: &[Plan]) -> Vec<Seat> {
    let mut makers: Vec<&str> = vec![];
    plans
        .iter()
        .map(|p| {
            let first = !makers.contains(&p.maker.as_str());
            if first {
                makers.push(&p.maker);
            }
            cfg.accounts.get(&p.id).copied().unwrap_or(if first && makers.len() <= 3 { Seat::Bar } else { Seat::Panel })
        })
        .collect()
}

/// The same account can be read in more than one way: keep the newest numbers, in the order of first sight.
pub fn merge(all: Vec<Plan>) -> Vec<Plan> {
    let mut out: Vec<Plan> = vec![];
    for p in all {
        match out.iter_mut().find(|o| o.id == p.id) {
            Some(o) if p.seen > o.seen => *o = p,
            Some(_) => {}
            None => out.push(p),
        }
    }
    out
}

fn num(v: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|k| v.get(k).filter(|x| !x.is_null())).and_then(|x| x.as_f64().or_else(|| x.as_str()?.parse().ok()))
}
/// Whole seconds, within reason: what is read may be anything.
fn secs(n: f64) -> i64 {
    n.clamp(0.0, 1e11) as i64
}
fn length(minutes: Option<f64>) -> i64 {
    secs(minutes.unwrap_or(0.0) * 60.0)
}
/// A moment as Unix seconds, or written out: `2026-12-26T17:50:51.000Z`.
fn moment(v: &Value) -> Option<i64> {
    if let Some(n) = v.as_f64() {
        // Some count in thousandths.
        return Some(secs(if n > 1e11 { n / 1000.0 } else { n }));
    }
    let s = v.as_str()?;
    valid_date_shape(s)?;
    if s.len() != 10 {
        valid_datetime(s)?;
    }
    let day = Date::parse(s.get(..10)?)?;
    let part = |r: std::ops::Range<usize>| s.get(r).and_then(|x| x.parse::<i64>().ok());
    let mut t = day.days() * DAY;
    if s.len() > 10 {
        t += part(11..13)? * 3600 + part(14..16)? * 60 + part(17..19).unwrap_or(0);
    }
    // `+02:00` at the end.
    let zone = s.len().checked_sub(6).and_then(|i| s.get(i..)).filter(|z| s.len() > 19 && z.starts_with(['+', '-']) && z.as_bytes()[3] == b':');
    if let Some(z) = zone {
        let away = z.get(1..3)?.parse::<i64>().ok()? * 3600 + z.get(4..6)?.parse::<i64>().ok()? * 60;
        t -= if z.starts_with('-') { -away } else { away };
    }
    Some(t)
}

fn valid_date_shape(s: &str) -> Option<()> {
    let b = s.as_bytes();
    if !s.is_ascii() || b.len() < 10 || b[4] != b'-' || b[7] != b'-' ||
        !b[..4].iter().chain(&b[5..7]).chain(&b[8..10]).all(u8::is_ascii_digit) {
        return None;
    }
    Some(())
}

/// Validate the clock and zone before converting a timestamp.
fn valid_datetime(s: &str) -> Option<()> {
    let b = s.as_bytes();
    if !s.is_ascii() || b.len() < 20 || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let number = |a: usize, z: usize| {
        let field = s.get(a..z)?;
        field.bytes().all(|c| c.is_ascii_digit()).then(|| field.parse::<u32>().ok()).flatten()
    };
    if number(11, 13)? > 23 || number(14, 16)? > 59 || number(17, 19)? > 59 {
        return None;
    }
    let mut i = 19;
    if b.get(i) == Some(&b'.') {
        i += 1;
        let start = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) { i += 1; }
        if i == start { return None; }
    }
    let zone = s.get(i..)?;
    if zone != "Z" {
        let z = zone.as_bytes();
        if z.len() != 6 || !matches!(z[0], b'+' | b'-') || z[3] != b':' {
            return None;
        }
        if number(i + 1, i + 3)? > 23 || number(i + 4, i + 6)? > 59 {
            return None;
        }
    }
    Some(())
}

/// A record timestamp suitable for anchoring a relative Codex deadline.
fn record_time(v: &Value) -> Option<i64> {
    if v.as_str().is_some_and(|s| s.len() == 10) {
        return None;
    }
    moment(v).filter(|t| *t > 0)
}

/// What Claude Code passes to a status line command on stdin.
pub fn claude(json: &str, seen: i64) -> Option<Plan> {
    let v: Value = serde_json::from_str(json).ok()?;
    let limits = v.get("rate_limits")?;
    let win = |k: &str, length: i64| {
        let w = limits.get(k)?;
        Some(Window { label: String::new(), used: num(w, &["used_percentage"]).filter(|v| (0.0..=100.0).contains(v))? as f32, resets_at: num(w, &["resets_at"]).map(secs).unwrap_or(0), length })
    };
    let windows: Vec<_> = [win("five_hour", 5 * 3600), win("seven_day", 7 * DAY)].into_iter().flatten().collect();
    (!windows.is_empty()).then(|| Plan { id: "claude".into(), name: "Claude".into(), maker: "Claude".into(), windows, seen, spare: 0 })
}

/// The last limits recorded in a Codex session file (one JSON object per line).
pub fn codex(jsonl: &str, seen: i64) -> Option<Plan> {
    jsonl.lines().rev().filter(|l| l.contains("rate_limits")).find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        let limits = v.pointer("/payload/rate_limits").or_else(|| v.get("rate_limits"))?;
        let mut windows = vec![];
        for k in ["primary", "secondary"] {
            let Some(w) = limits.get(k).filter(|w| w.is_object()) else { continue };
            let long = num(w, &["window_minutes"]).map(|m| length(Some(m))).unwrap_or(if k == "primary" { 5 * 3600 } else { 7 * DAY });
            let absolute = num(w, &["resets_at", "resetsAt", "reset_at"]).filter(|n| n.is_finite()).map(secs);
            let Some(resets_at) = absolute.filter(|t| *t > 0).or_else(|| record_time(v.get("timestamp")?).and_then(|at| {
                let delta = num(w, &["resets_in_seconds"])?;
                if !delta.is_finite() || delta < 0.0 { return None; }
                at.checked_add(secs(delta)).filter(|t| *t > 0)
            })).or_else(|| absolute.filter(|t| *t == 0)) else { continue };
            let Some(used) = num(w, &["used_percent", "usedPercent"]).filter(|v| (0.0..=100.0).contains(v)) else { continue };
            windows.push(Window { label: String::new(), used: used as f32, resets_at, length: long });
        }
        (!windows.is_empty()).then(|| Plan { id: "codex".into(), name: "Codex".into(), maker: "Codex".into(), windows, seen, spare: 0 })
    })
}

/// What `agy usage --json` answers: quotas by group of models, each with a few windows. Only what is
/// plainly said counts; a window that is not understood is left out rather than guessed.
pub fn antigravity(json: &str, seen: i64) -> Option<Plan> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    if text(&v, "status") != "SUCCESS" || v.pointer("/command/name")?.as_str()? != "usage" {
        return None;
    }
    let mut windows: Vec<Window> = vec![];
    for g in v.pointer("/command/data/groups")?.as_array()? {
        let label = text(g, "name");
        let Some(buckets) = g.get("buckets").and_then(Value::as_array).filter(|_| !label.is_empty()) else { continue };
        for b in buckets {
            let length = match text(b, "window").as_str() {
                "5h" => 5 * 3600,
                "weekly" => 7 * DAY,
                _ => continue,
            };
            let Some(left) = b.get("remaining_fraction").and_then(Value::as_f64).filter(|f| (0.0..=1.0).contains(f)) else { continue };
            let used = (100.0 * (1.0 - left)) as f32;
            let resets_at = b.get("reset_time").filter(|t| t.is_string()).and_then(record_time).unwrap_or(0);
            let group = label.strip_suffix(" Models").unwrap_or(&label);
            let period = if length == 5 * 3600 { "5h" } else { "Week" };
            let w = Window { label: format!("{group} · {period}"), used, resets_at, length };
            // Said twice: the fuller one, so that nothing looks freer than it is.
            match windows.iter_mut().find(|o| o.label == w.label && o.length == length) {
                Some(o) if w.used > o.used || (w.used == o.used && o.resets_at == 0 && w.resets_at > 0) => *o = w,
                Some(_) => {}
                None => windows.push(w),
            }
        }
    }
    (!windows.is_empty()).then(|| Plan { id: "antigravity".into(), name: "Antigravity".into(), maker: "Antigravity".into(), windows, seen, spare: 0 })
}

/// One of the files in which T3 Code keeps what it knows about a provider.
pub fn t3(json: &str) -> Option<Plan> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
    if v.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let limits = v.get("usageLimits")?;
    let windows: Vec<_> = limits
        .get("windows")?
        .as_array()?
        .iter()
        .filter_map(|w| {
            let label = w.get("label").and_then(Value::as_str).unwrap_or_default();
            Some(Window {
                label: if ["", "Session", "Weekly", "Monthly", "Overall"].contains(&label) { String::new() } else { label.into() },
                used: num(w, &["usedPercent"]).filter(|v| (0.0..=100.0).contains(v))? as f32,
                resets_at: w.get("resetsAt").and_then(moment).unwrap_or(0),
                length: length(num(w, &["windowDurationMins"])),
            })
        })
        .collect();
    let (driver, instance) = (text("driver"), text("instanceId"));
    let maker = match driver {
        "claudeAgent" => "Claude".into(),
        "opencode" => "OpenCode".into(),
        d => crate::i18n::capital(d),
    };
    let id = match instance {
        "claudeAgent" => "claude",
        "" => driver,
        i => i,
    };
    if windows.is_empty() || id.is_empty() {
        return None;
    }
    Some(Plan {
        id: id.into(),
        name: if text("displayName").is_empty() { maker.clone() } else { text("displayName").into() },
        maker,
        windows,
        seen: limits.get("checkedAt").and_then(moment).unwrap_or(0),
        spare: limits.pointer("/resetCredits/availableCount").and_then(Value::as_u64).unwrap_or(0) as u32,
    })
}

/// Numbers somebody writes down for us: one account, a list of them, or `{"accounts": […]}`.
/// `{"name": "…", "windows": [{"label": "…", "used": 42, "of": 100, "resets_at": …, "minutes": 10080}]}`
pub fn own(json: &str, from: &str, seen: i64) -> Vec<Plan> {
    if let Some(p) = t3(json) {
        return vec![p];
    }
    let Ok(v) = serde_json::from_str::<Value>(json) else { return vec![] };
    let list = match v.get("accounts").unwrap_or(&v) {
        Value::Array(a) => a.clone(),
        one => vec![one.clone()],
    };
    let plan = |v: &Value| {
        let name = v.get("name")?.as_str()?.to_string();
        let one = |w: &Value| {
            let of = if w.get("of").is_some() { num(w, &["of"]).filter(|o| o.is_finite() && *o > 0.0)? } else { 100.0 };
            Some(Window {
                label: w.get("label").and_then(Value::as_str).unwrap_or_default().into(),
                used: (num(w, &["used"]).filter(|u| u.is_finite())? / of * 100.0).clamp(0.0, 100.0) as f32,
                resets_at: w.get("resets_at").and_then(moment).unwrap_or(0),
                length: length(num(w, &["minutes"])),
            })
        };
        let windows: Vec<_> = v.get("windows")?.as_array()?.iter().filter_map(one).collect();
        let seen = v.get("seen").and_then(moment).unwrap_or(seen);
        (!windows.is_empty()).then(|| Plan { id: format!("{from}#{name}"), maker: name.clone(), name, windows, seen, spare: 0 })
    };
    list.iter().filter_map(plan).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_timestamps_reject_invalid_clocks_and_zones() {
        let m = |s: &str| moment(&Value::String(s.into()));
        for bad in [
            "1970-01-02T25:00:00Z",
            "1970-01-02T00:00:00+25:00",
            "1970-01-02T00:00:00+01:60",
            "1970-01-02T00:00:00garbage",
            "1970-01-02X00:00:00Z",
            "1970-1-02x",
            "1970-02-30",
        ] {
            assert_eq!(m(bad), None, "{bad}");
        }
        assert_eq!(m("1970-01-01"), Some(0));
        assert_eq!(m("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(m("1970-01-02"), Some(86_400));
        assert_eq!(m("1970-01-02T00:30:00.123+01:00"), Some(84_600));
        assert_eq!(moment(&serde_json::json!(1_700_000_000)), Some(1_700_000_000));
        assert_eq!(moment(&serde_json::json!(1_700_000_000_000i64)), Some(1_700_000_000));
    }

    #[test]
    fn provider_reset_does_not_invent_a_deadline() {
        let json = r#"{"name":"Fixture","windows":[{"used":42,"resets_at":"1970-01-02T25:00:00Z"},{"used":21,"resets_at":"1970-01-03"}]}"#;
        let plans = own(json, "fixture", 100);
        assert_eq!(plans[0].windows[0].resets_at, 0);
        assert_eq!(plans[0].windows[0].used, 42.0);
        assert_eq!(plans[0].windows[1].resets_at, 172_800);
        let third = r#"{"driver":"cursor","usageLimits":{"windows":[{"usedPercent":12,"resetsAt":"1970-01-02T00:00:00+25:00"},{"usedPercent":25,"resetsAt":"1970-01-02T01:00:00+01:00"}],"checkedAt":"1970-01-02T25:00:00Z"}}"#;
        let other = t3(third).unwrap();
        assert_eq!(other.windows[0].resets_at, 0);
        assert_eq!(other.windows[0].used, 12.0);
        assert_eq!(other.windows[1].resets_at, 86_400);
        assert_eq!(other.seen, 0);
    }

    #[test]
    fn antigravity_reset_respects_timezone_boundaries() {
        for (reset, expected) in [
            ("1970-01-02T00:30:00+01:00", 84_600),
            ("1970-01-02T00:30:00.123+01:00", 84_600),
            ("1970-01-02T23:30:00-01:00", 174_600),
            ("1970-01-02T00:30:00+25:00", 0),
            ("1970-01-02T00:30:00+01:60", 0),
            ("1970-01-02T00:30:00garbage", 0),
        ] {
            let json = format!(
                r#"{{"status":"SUCCESS","command":{{"name":"usage","data":{{"groups":[{{"name":"Gemini Models","buckets":[{{"window":"5h","remaining_fraction":0.5,"reset_time":"{reset}"}}]}}]}}}}}}"#
            );
            let p = antigravity(&json, 0).unwrap();
            assert_eq!(p.windows[0].resets_at, expected, "{reset}");
        }
    }

    #[test]
    fn claude_rejects_invalid_percentages_without_losing_valid_siblings() {
        for bad in ["101", "-1", "\"NaN\"", "\"inf\""] {
            let json = format!(
                r#"{{"rate_limits":{{"five_hour":{{"used_percentage":{bad}}},"seven_day":{{"used_percentage":42,"resets_at":2000}}}}}}"#
            );
            let p = claude(&json, 100).unwrap();
            assert_eq!(p.windows, [win(42.0, 2000, 7 * DAY)], "{bad}");
        }
        for valid in [0, 100] {
            let json = format!(
                r#"{{"rate_limits":{{"five_hour":{{"used_percentage":{valid}}}}}}}"#
            );
            assert_eq!(claude(&json, 100).unwrap().windows[0].used, valid as f32);
        }
    }
    fn win(used: f32, resets_at: i64, length: i64) -> Window {
        Window { label: String::new(), used, resets_at, length }
    }
    #[test]
    fn codex_null_aliases_do_not_hide_valid_quota() {
        let input = r#"{"timestamp":100,"rate_limits":{"primary":{"used_percent":null,"usedPercent":95,"resets_at":null,"resetsAt":1000,"window_minutes":300}}}"#;
        let p = codex(input, 120).expect("valid aliases must produce a plan");
        assert_eq!(p.main(Number::Session, 120), Some(win(95.0, 1000, 5 * 3600)));
        assert_eq!(p.main(Number::Session, 1000), None);
        let canonical = r#"{"rate_limits":{"primary":{"used_percent":10,"usedPercent":99,"resets_at":999,"resetsAt":2000}}}"#;
        assert_eq!(codex(canonical, 120).unwrap().windows, [win(10.0, 999, 5 * 3600)]);
        let malformed = r#"{"rate_limits":{"primary":{"used_percent":"bad","usedPercent":95,"resets_at":1000}}}"#;
        assert!(codex(malformed, 120).is_none());
    }
    #[test]
    fn reads_claude() {
        let p = claude(r#"{"model":{},"rate_limits":{"five_hour":{"used_percentage":34,"resets_at":1000},"seven_day":{"used_percentage":58.5,"resets_at":2000}}}"#, 5).unwrap();
        assert_eq!(p.windows, [win(34.0, 1000, 18000), win(58.5, 2000, 7 * DAY)]);
        assert_eq!(claude(r#"{"rate_limits":{}}"#, 0), None);
        assert_eq!(claude("nope", 0), None);
    }
    #[test]
    fn reads_the_last_codex_line() {
        let f = "{\"timestamp\":100,\"payload\":{\"type\":\"token_count\",\"rate_limits\":{\"primary\":{\"used_percent\":10.0,\"window_minutes\":300,\"resets_at\":50}}}}\n{\"x\":1}\n{\"timestamp\":100,\"payload\":{\"rate_limits\":{\"primary\":{\"used_percent\":46.0,\"window_minutes\":300,\"resets_at\":99},\"secondary\":{\"used_percent\":61.0,\"window_minutes\":10080,\"resets_in_seconds\":10}}}}\nbroken rate_limits";
        assert_eq!(codex(f, 100).unwrap().windows, [win(46.0, 99, 18000), win(61.0, 110, 7 * DAY)]);
    }
    #[test]
    fn incomplete_codex_window_does_not_hide_valid_sibling() {
        let input = r#"{"rate_limits":{"primary":{"used_percent":42,"resets_at":1000},"secondary":{"used_percent":70}}}"#;
        let plan = codex(input, 100).unwrap();
        assert_eq!(plan.windows, [win(42.0, 1000, 18000)]);
        let reversed = r#"{"rate_limits":{"primary":{"used_percent":42},"secondary":{"used_percent":70,"resets_at":2000}}}"#;
        assert_eq!(codex(reversed, 100).unwrap().windows, [win(70.0, 2000, 7 * DAY)]);
    }

    #[test]
    fn codex_zero_absolute_reset_uses_relative_deadline() {
        let input = r#"{"timestamp":100,"rate_limits":{"primary":{"used_percent":95,"resets_at":0,"resets_in_seconds":50}}}"#;
        let parsed = codex(input, 120).unwrap();
        assert_eq!(parsed.main(Number::Session, 149), Some(win(95.0, 150, 5 * 3600)));
        assert_eq!(parsed.main(Number::Session, 150), None);
        let unknown = r#"{"rate_limits":{"primary":{"used_percent":95,"resets_at":0}}}"#;
        assert_eq!(codex(unknown, 120).unwrap().windows[0].resets_at, 0);
    }
    #[test]
    fn expired_preferred_duration_cannot_hide_active_window() {
        let session = win(30.0, 9000, 5 * 3600);
        let week = win(40.0, 9000, 7 * DAY + 60);
        let p = plan(&[
            win(95.0, 1000, 3600),
            session.clone(),
            win(95.0, 1000, 7 * DAY),
            week.clone(),
        ]);
        assert_eq!(p.main(Number::Session, 1000), Some(session));
        assert_eq!(p.main(Number::Week, 1000), Some(week));
    }
    #[test]
    fn expiry_boundary_preserves_scope_and_active_duration_preference() {
        for (which, preferred_length, other_length) in [
            (Number::Session, 3600, 5 * 3600),
            (Number::Week, 7 * DAY, 6 * DAY),
        ] {
            let preferred = win(30.0, 1000, preferred_length);
            let other = win(80.0, 1001, other_length);
            let mut p = plan(&[preferred.clone(), other.clone()]);
            for _ in 0..2 {
                assert_eq!(p.main(which, 999), Some(preferred.clone()));
                assert_eq!(p.main(which, 1000), Some(other.clone()));
                assert_eq!(p.main(which, 1001), None);
                p.windows.reverse();
            }
        }
        let all = win(10.0, 1000, 3600);
        let model = Window { label: "Model session".into(), ..win(80.0, 0, 3600) };
        let p = plan(&[all.clone(), model.clone()]);
        assert_eq!(p.main(Number::Session, 999), Some(all));
        assert_eq!(p.main(Number::Session, 1000), None);
        assert_eq!(p.main(Number::Fullest, 1000), None);
        assert_eq!(plan(&[model.clone()]).main(Number::Session, i64::MAX), Some(model));
    }
    fn plan(windows: &[Window]) -> Plan {
        Plan { windows: windows.to_vec(), ..Default::default() }
    }
    #[test]
    fn a_week_does_not_stand_in_for_a_session() {
        let p = plan(&[win(70.0, 0, 7 * DAY)]);
        assert_eq!(p.main(Number::Session, 0), None);
        assert_eq!(p.main(Number::Week, 0).unwrap().used, 70.0);
        assert_eq!(p.main(Number::Fullest, 0).unwrap().used, 70.0);
    }
    #[test]
    fn a_session_does_not_stand_in_for_a_week() {
        let p = plan(&[win(42.0, 0, 5 * 3600)]);
        assert_eq!(p.main(Number::Week, 0), None);
        assert_eq!(p.main(Number::Session, 0).unwrap().used, 42.0);
        assert_eq!(p.main(Number::Fullest, 0).unwrap().used, 42.0);
    }
    #[test]
    fn with_both_windows_each_choice_finds_its_own() {
        let (session, week) = (win(20.0, 0, 5 * 3600), win(60.0, 0, 7 * DAY));
        for p in [plan(&[session.clone(), week.clone()]), plan(&[week.clone(), session.clone()])] {
            assert_eq!(p.main(Number::Session, 0), Some(session.clone()));
            assert_eq!(p.main(Number::Week, 0), Some(week.clone()));
            assert_eq!(p.main(Number::Fullest, 0), Some(week.clone()));
        }
    }
    #[test]
    fn a_model_limit_does_not_fill_in_for_the_whole_plan() {
        let model = |length| Window { label: "Model".into(), ..win(90.0, 0, length) };
        assert_eq!(plan(&[win(10.0, 0, 7 * DAY), model(5 * 3600)]).main(Number::Session, 0), None);
        assert_eq!(plan(&[win(10.0, 0, 5 * 3600), model(7 * DAY)]).main(Number::Week, 0), None);
        // With nothing on the whole plan, a model speaks for it, but only for its own period.
        let only = plan(&[model(5 * 3600)]);
        assert_eq!(only.main(Number::Session, 0), Some(model(5 * 3600)));
        assert_eq!(only.main(Number::Week, 0), None);
        let only = plan(&[model(7 * DAY)]);
        assert_eq!(only.main(Number::Week, 0), Some(model(7 * DAY)));
        assert_eq!(only.main(Number::Session, 0), None);
    }
    #[test]
    fn periods_of_other_lengths() {
        let of = |length, which| plan(&[win(1.0, 0, length)]).main(which, 0).is_some();
        for (length, session, week) in [
            (0, false, false),
            (3600, true, false),
            (DAY, true, false),
            (2 * DAY - 1, true, false),
            (2 * DAY, false, true),
            (7 * DAY - 60, false, true),
            (11 * DAY - 1, false, true),
            (11 * DAY, false, false),
            (31 * DAY, false, false),
        ] {
            assert_eq!((of(length, Number::Session), of(length, Number::Week), of(length, Number::Fullest)), (session, week, true), "{length}");
        }
        assert_eq!(plan(&[]).main(Number::Session, 0), None);
    }
    #[test]
    fn a_codex_window_left_alone_keeps_its_period() {
        let week = codex(r#"{"rate_limits":{"primary":{"used_percent":42},"secondary":{"used_percent":70,"resets_at":2000}}}"#, 100).unwrap();
        assert_eq!(week.main(Number::Session, 100), None);
        let session = codex(r#"{"rate_limits":{"primary":{"used_percent":42,"resets_at":1000},"secondary":{"used_percent":70}}}"#, 100).unwrap();
        assert_eq!(session.main(Number::Week, 100), None);
    }

    #[test]
    fn codex_relative_reset_uses_record_time_not_file_time() {
        let line = r#"{"timestamp":100,"payload":{"rate_limits":{"primary":{"used_percent":95,"resets_in_seconds":50}}}}"#;
        let first = codex(line, 110).unwrap();
        let repeated = codex(line, 300).unwrap();
        assert_eq!(first.windows[0].resets_at, 150);
        assert_eq!(repeated.windows[0].resets_at, 150);
        assert!(repeated.main(Number::Session, 300).is_none());
        let fresh = line.replace("100", "400");
        assert_eq!(codex(&fresh, 500).unwrap().windows[0].resets_at, 450);
        let absolute = r#"{"rate_limits":{"primary":{"used_percent":95,"resets_at":900,"resets_in_seconds":50}}}"#;
        assert_eq!(codex(absolute, 300).unwrap().windows[0].resets_at, 900);
        let unknown = r#"{"rate_limits":{"primary":{"used_percent":95,"resets_in_seconds":50}}}"#;
        assert!(codex(unknown, 300).is_none());
        assert_eq!(codex(&format!("{line}\nmalformed rate_limits"), 300).unwrap().windows[0].resets_at, 150);
    }

    #[test]
    fn codex_rejects_invalid_relative_deadline_evidence() {
        let line = |stamp: &str, delta: &str| format!(r#"{{"timestamp":{stamp},"rate_limits":{{"primary":{{"used_percent":95,"resets_in_seconds":{delta}}}}}}}"#);
        assert_eq!(codex(&line(r#""1970-01-01T02:02:00+02:00""#, "30"), 500).unwrap().windows[0].resets_at, 150);
        assert_eq!(codex(&line(r#""1970-01-01T00:02:00.250Z""#, "30"), 500).unwrap().windows[0].resets_at, 150);
        for stamp in ["0", "-1", r#""1970-01-01T00:00:00Z""#, r#""1970-01-01T00:02:00+0200""#, r#""1970-01-01T25:02:00Z""#, r#""1970-01-01T+1:02:00Z""#, r#""1970-01-01T00:+2:00Z""#, r#""1970-01-01T00:02:00++1:00""#, r#""1970-01-01T00:02:00+00:99""#, r#""1970-01-01X00:02:00Z""#] {
            assert!(codex(&line(stamp, "30"), 500).is_none(), "{stamp}");
        }
        assert!(codex(&line("120", "-30"), 500).is_none());
        let older = line("120", "30");
        let newer = line("0", "30");
        assert_eq!(codex(&format!("{older}\n{newer}"), 500).unwrap().windows[0].resets_at, 150);
        let sibling = r#"{"timestamp":0,"rate_limits":{"primary":{"used_percent":95,"resets_in_seconds":30},"secondary":{"used_percent":50,"resets_at":900}}}"#;
        assert_eq!(codex(sibling, 500).unwrap().windows[0].resets_at, 900);
    }

    #[test]
    fn claude_keeps_usage_without_a_reset_time() {
        let p = claude(r#"{"rate_limits":{"five_hour":{"used_percentage":42},"seven_day":{"used_percentage":17,"resets_at":2000}}}"#, 100).unwrap();
        assert_eq!(p.windows, [win(42.0, 0, 18000), win(17.0, 2000, 7 * DAY)]);
        assert!(claude(r#"{"rate_limits":{"five_hour":{}}}"#, 100).is_none());
    }

    #[test]
    fn codex_rejects_impossible_usage_and_recovers_older_record() {
        let old = r#"{"rate_limits":{"primary":{"used_percent":42,"resets_at":1000}}}"#;
        for bad in ["101", "-1", "\"NaN\""] {
            let new = format!(r#"{{"rate_limits":{{"primary":{{"used_percent":{bad},"resets_at":2000}}}}}}"#);
            let p = codex(&format!("{old}\n{new}"), 100).unwrap();
            assert_eq!(p.windows[0].used, 42.0);
        }
    }

    #[test]
    fn t3_skips_invalid_percentages() {
        let data = r#"{"driver":"cursor","usageLimits":{"windows":[{"usedPercent":101},{"usedPercent":"NaN"},{"usedPercent":42}]}}"#;
        let plan = t3(data).unwrap();
        assert_eq!(plan.windows.len(), 1);
        assert_eq!(plan.windows[0].used, 42.0);
    }

    #[test]
    fn antigravity_equal_usage_keeps_known_reset() {
        let input = r#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini","buckets":[{"window":"5h","remaining_fraction":0.5},{"window":"5h","remaining_fraction":0.5,"reset_time":"1970-01-02T00:00:00Z"}]}]}}}"#;
        assert_eq!(antigravity(input, 0).unwrap().windows[0].resets_at, DAY);
    }

    #[test]
    fn custom_zero_capacity_is_not_a_percentage() {
        let p = own(r#"{"name":"Budget","windows":[{"used":5,"of":0},{"used":25,"of":100}]}"#, "fixture", 0);
        assert_eq!(p[0].windows.len(), 1);
        assert_eq!(p[0].windows[0].used, 25.0);
    }

    #[test]
    fn custom_nonfinite_usage_is_ignored() {
        let data = r#"{"name":"Budget","windows":[{"used":"NaN"},{"used":"inf"},{"used":"-inf"},{"used":25},{"used":300},{"used":-1}]}"#;
        let plans = own(data, "fixture", 0);
        let got: Vec<_> = plans[0].windows.iter().map(|w| w.used).collect();
        assert_eq!(got, [25.0, 100.0, 0.0]);
        assert!(own(r#"{"name":"Budget","windows":[{"used":"NaN"}]}"#, "fixture", 0).is_empty());
    }

    const AGY: &str =r#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.7431396245956421,"reset_time":"2027-01-01T06:43:34Z"},{"id":"gemini-5h","name":"Five Hour Limit Remaining","window":"5h","remaining_fraction":0.8603018522262573,"reset_time":"2026-12-25T21:22:00Z"}]}]}},"usage":{"total_tokens":0}}"#;
    #[test]
    fn reads_antigravity() {
        let p = antigravity(AGY, 7).unwrap();
        assert_eq!((p.id.as_str(), p.name.as_str(), p.maker.as_str(), p.seen), ("antigravity", "Antigravity", "Antigravity", 7));
        let at = |s: &str| moment(&Value::String(s.into())).unwrap();
        let got: Vec<_> = p.windows.iter().map(|w| (w.label.as_str(), w.resets_at, w.length)).collect();
        assert_eq!(got, [("Gemini · Week", at("2027-01-01T06:43:34Z"), 7 * DAY), ("Gemini · 5h", at("2026-12-25T21:22:00Z"), 18000)]);
        assert!((p.windows[0].used - 25.686).abs() < 0.001 && (p.windows[1].used - 13.9698).abs() < 0.001);
    }
    #[test]
    fn makes_up_no_antigravity_quota() {
        let with = |buckets: &str| antigravity(&format!(r#"{{"status":"SUCCESS","command":{{"name":"usage","data":{{"groups":[{{"name":"G","buckets":[{buckets}]}}]}}}}}}"#), 0);
        for bad in [
            "",
            r#"{"window":"5h"}"#,
            r#"{"window":"5h","remaining_fraction":1.01}"#,
            r#"{"window":"5h","remaining_fraction":-0.1}"#,
            r#"{"window":"5h","remaining_fraction":"0.5"}"#,
            r#"{"window":"5h","remaining_fraction":null}"#,
            r#"{"window":"monthly","remaining_fraction":0.5}"#,
            r#"{"remaining_fraction":0.5}"#,
        ] {
            assert_eq!(with(bad), None, "{bad}");
        }
        for bad in ["", "nope", "{}", r#"{"status":"SUCCESS"}"#, &AGY.replace("SUCCESS", "ERROR"), &AGY.replace(r#""name":"usage""#, r#""name":"other""#)] {
            assert_eq!(antigravity(bad, 0), None, "{bad}");
        }
        let w = with(r#"{"window":"5h","remaining_fraction":0},{"window":"weekly","remaining_fraction":1,"reset_time":"soon"}"#).unwrap().windows;
        assert_eq!(w.iter().map(|w| (w.used, w.resets_at)).collect::<Vec<_>>(), [(100.0, 0), (0.0, 0)]);
        let twice = with(r#"{"window":"5h","remaining_fraction":0.75},{"window":"5h","remaining_fraction":0.25},{"window":"5h","remaining_fraction":0.5}"#).unwrap();
        assert_eq!(twice.windows.iter().map(|w| w.used).collect::<Vec<_>>(), [75.0]);
        let two = AGY.replace(r#""groups":["#, r#""groups":[{"name":"Other","buckets":[{"window":"5h","remaining_fraction":0.5}]},"#);
        let p = antigravity(&two, 0).unwrap();
        assert_eq!(p.windows.iter().map(|w| w.label.as_str()).collect::<Vec<_>>(), ["Other · 5h", "Gemini · Week", "Gemini · 5h"]);
        assert_eq!(p.main(Number::Fullest, 0).unwrap().used, 50.0);
        assert_eq!(p.main(Number::Fullest, i64::MAX / 2).unwrap().used, 50.0, "without a reset time nothing is known to be over");
    }
    const T3: &str =r#"{"displayName":"Work","driver":"cursor","instanceId":"cursor_work","enabled":true,"auth":{"x":1},"usageLimits":{"checkedAt":"1970-01-02T00:00:10.500Z","windows":[
        {"id":"a","kind":"monthly","label":"Other Models","usedPercent":100,"resetsAt":"1970-01-03T01:00:00.000Z","windowDurationMins":44640},
        {"id":"t","kind":"monthly","label":"Overall","usedPercent":66.6,"resetsAt":"1970-01-03T01:00:00.000Z","windowDurationMins":44640}],"resetCredits":{"availableCount":2}}}"#;
    #[test]
    fn reads_t3_code() {
        let p = t3(T3).unwrap();
        assert_eq!((p.id.as_str(), p.name.as_str(), p.maker.as_str(), p.seen, p.spare), ("cursor_work", "Work", "Cursor", DAY + 10, 2));
        assert_eq!(p.windows[1], win(66.6, 2 * DAY + 3600, 44640 * 60));
        assert_eq!(p.main(Number::Fullest, 0).unwrap().used, 66.6, "one model being used up is not the whole plan");
        assert_eq!(t3(r#"{"driver":"claudeAgent","instanceId":"claudeAgent","usageLimits":{"windows":[{"label":"Weekly","usedPercent":3}]}}"#).unwrap().id, "claude");
        for bad in ["", "[]", "{}", r#"{"driver":"x","usageLimits":{"windows":[],"unavailable":{}}}"#, &T3.replace("true", "false")] {
            assert_eq!(t3(bad), None, "{bad}");
        }
    }
    #[test]
    fn reads_what_people_write() {
        let p = own(r#"[{"name":"Budget","windows":[{"label":"Tokens","used":5,"of":20,"resets_at":"1970-01-02","minutes":60}]},{"name":"empty","windows":[]},7]"#, "f", 9);
        assert_eq!((p.len(), p[0].id.as_str(), p[0].windows[0].used, p[0].windows[0].resets_at, p[0].seen), (1, "f#Budget", 25.0, DAY, 9));
        assert_eq!(own(r#"{"accounts":[{"name":"A","windows":[{"used":300}]}]}"#, "f", 0)[0].windows[0].used, 100.0);
        assert_eq!(own(T3, "f", 0)[0].id, "cursor_work");
        assert!(own("{", "f", 0).is_empty() && own("{}", "f", 0).is_empty());
    }
    #[test]
    fn knows_moments() {
        let m = |s: &str| moment(&Value::String(s.into()));
        assert_eq!(m("1970-01-01T02:00:00+02:00"), Some(0));
        assert_eq!(m("1970-01-01T00:00:05.250Z"), Some(5));
        assert_eq!(moment(&serde_json::json!(1_700_000_000_000i64)), Some(1_700_000_000));
        assert_eq!((m("soon"), m("1970-01-01T"), m("ąęśćżźółnń")), (None, None, None));
    }
    #[test]
    fn the_newest_reading_counts() {
        let p = |id: &str, seen| Plan { id: id.into(), seen, ..Default::default() };
        let m = merge(vec![p("a", 1), p("b", 5), p("a", 3), p("b", 2)]);
        assert_eq!(m.iter().map(|p| (p.id.as_str(), p.seen)).collect::<Vec<_>>(), [("a", 3), ("b", 5)]);
    }
    #[test]
    fn one_account_of_each_service_is_on_the_bar() {
        let p = |id: &str, maker: &str| Plan { id: id.into(), maker: maker.into(), ..Default::default() };
        let all = [p("a", "A"), p("a2", "A"), p("b", "B"), p("c", "C"), p("d", "D")];
        let mut cfg = Ai::default();
        assert_eq!(seats(&cfg, &all), [Seat::Bar, Seat::Panel, Seat::Bar, Seat::Bar, Seat::Panel]);
        cfg.accounts = [("a".to_string(), Seat::Hidden), ("a2".to_string(), Seat::Bar)].into();
        assert_eq!(seats(&cfg, &all)[..2], [Seat::Hidden, Seat::Bar]);
    }
    #[test]
    fn predicts() {
        let w = win(80.0, 18000, 18000);
        assert!(w.runs_out(9000).is_some_and(|s| (s - 2250).abs() < 3));
        assert_eq!((w.gone(9000), w.gone(-1), w.gone(18000)), (Some(0.5), None, None));
        assert_eq!((win(30.0, 7 * DAY, 7 * DAY).runs_out(5 * DAY), win(9.0, 18000, 18000).runs_out(10), win(50.0, 0, 0).runs_out(5)), (None, None, None));
    }
    #[test]
    fn a_reading_expires_at_its_reset_and_not_before() {
        let w = win(80.0, 1000, 18000);
        assert_eq!([w.expired(999), w.expired(1000), w.expired(1001), w.expired(i64::MAX)], [false, true, true, true]);
        assert!(!win(80.0, 0, 18000).expired(i64::MAX), "nobody said when it resets");
    }
    #[test]
    fn a_passed_reset_makes_up_no_number() {
        for (length, which) in [(5 * 3600, Number::Session), (7 * DAY, Number::Week)] {
            let p = plan(&[win(80.0, 1000, length)]);
            let kept = p.clone();
            for which in [which, Number::Fullest] {
                assert_eq!(p.main(which, 999), Some(win(80.0, 1000, length)));
                for now in [1000, 1001, 1000 + 3 * length] {
                    assert_eq!(p.main(which, now), None, "{which:?} at {now}");
                }
            }
            assert_eq!(p, kept, "neither the number nor the reset moves");
        }
    }
    #[test]
    fn a_fresh_window_stays_beside_an_expired_one() {
        let (session, week) = (win(95.0, 1000, 5 * 3600), win(30.0, 9000, 7 * DAY));
        let p = plan(&[session, week.clone()]);
        assert_eq!(p.main(Number::Session, 1000), None, "the week does not stand in");
        assert_eq!(p.main(Number::Week, 1000), Some(week.clone()));
        assert_eq!(p.main(Number::Fullest, 1000), Some(week));
    }
    #[test]
    fn equally_preferred_model_windows_show_the_most_used() {
        // Antigravity may expose separate Gemini and Claude quotas in the same period.
        let json = r#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[
            {"name":"Gemini Models","buckets":[
                {"window":"5h","remaining_fraction":0.8,"reset_time":"2030-01-01T00:00:00Z"},
                {"window":"weekly","remaining_fraction":0.7,"reset_time":"2030-01-02T00:00:00Z"}]},
            {"name":"Claude Models","buckets":[
                {"window":"5h","remaining_fraction":0.05,"reset_time":"2030-01-01T00:00:00Z"},
                {"window":"weekly","remaining_fraction":0.1,"reset_time":"2030-01-02T00:00:00Z"}]}
        ]}}}"#;
        let mut p = antigravity(json, 100).unwrap();
        for _ in 0..2 {
            assert_eq!(p.main(Number::Session, 100).unwrap().used, 95.0);
            assert_eq!(p.main(Number::Week, 100).unwrap().used, 90.0);
            assert_eq!(p.main(Number::Fullest, 100).unwrap().used, 95.0);
            p.windows.reverse();
        }
        // An exhausted but expired window cannot hide an active one.
        let mut p = plan(&[
            Window { label: "A".into(), ..win(100.0, 500, 5 * 3600) },
            Window { label: "B".into(), ..win(80.0, 900, 5 * 3600) },
            Window { label: "C".into(), ..win(30.0, 900, 5 * 3600) },
        ]);
        assert_eq!(p.main(Number::Session, 500).unwrap().used, 80.0);
        // Explicit whole-plan numbers still take precedence, and period length still wins.
        p.windows.push(win(15.0, 900, 5 * 3600));
        assert_eq!(p.main(Number::Session, 500).unwrap().used, 15.0);
        let p = plan(&[win(20.0, 900, 3600), win(99.0, 900, 5 * 3600)]);
        assert_eq!(p.main(Number::Session, 500).unwrap().used, 20.0);
    }

    #[test]
    fn of_two_alike_the_one_still_known_speaks() {
        let model = |label: &str, resets_at| Window { label: label.into(), ..win(40.0, resets_at, 5 * 3600) };
        let p = plan(&[model("A", 1000), model("B", 9000)]);
        assert_eq!(p.main(Number::Session, 1000), Some(model("B", 9000)));
    }
    #[test]
    fn only_a_new_reading_brings_the_number_back() {
        let line = |used: u32, resets_at: i64| format!(r#"{{"rate_limits":{{"primary":{{"used_percent":{used},"resets_at":{resets_at}}}}}}}"#);
        let old = codex(&line(80, 1000), 500).unwrap();
        // Read again later, but saying the same about the same period.
        let again = merge(vec![old.clone(), codex(&line(80, 1000), 1500).unwrap()]);
        assert_eq!((again[0].seen, again[0].main(Number::Session, 1500)), (1500, None));
        let new = merge(vec![old, codex(&line(7, 19000), 1600).unwrap()]);
        assert_eq!(new[0].main(Number::Session, 1600), Some(win(7.0, 19000, 5 * 3600)));
    }
    #[test]
    fn news_comes_from_readings() {
        let w = |used, resets_at| win(used, resets_at, 5 * 3600);
        assert_eq!(news(&w(95.0, 1000), &w(2.0, 19000), 1200), Some(Turn::Fresh));
        assert_eq!(news(&w(95.0, 1000), &w(92.0, 19000), 1200), Some(Turn::NearlyOut), "a new period ran out again");
        assert_eq!(news(&w(95.0, 19000), &w(96.0, 19000), 1200), None);
        assert_eq!(news(&w(10.0, 19000), &w(91.0, 19000), 1200), Some(Turn::NearlyOut));
        assert_eq!(news(&w(10.0, 1000), &w(12.0, 19000), 1200), None);
    }
    #[test]
    fn a_first_sight_past_its_reset_still_warns_of_the_next_reading() {
        let w = |used, resets_at| win(used, resets_at, 5 * 3600);
        for (used, told) in [(95.0, Some(Turn::NearlyOut)), (90.0, Some(Turn::NearlyOut)), (89.0, None), (2.0, None)] {
            let mut seen = HashMap::new();
            assert_eq!(look(&mut seen, "k", &w(80.0, 1000), 5000), None);
            assert_eq!(seen["k"], Baseline::Expired, "no number is kept");
            assert_eq!(look(&mut seen, "k", &w(used, 19000), 5100), told, "{used}");
            assert_eq!(look(&mut seen, "k", &w(used, 19000), 5200), None, "said once");
        }
    }
    #[test]
    fn the_clock_alone_says_nothing() {
        for used in [10.0, 95.0] {
            let w = win(used, 1000, 5 * 3600);
            // Seen first before its reset, or only after it.
            for times in [[500, 999, 1000, 90000], [5000, 5001, 9000, 90000]] {
                let mut seen = HashMap::new();
                for now in times {
                    assert_eq!(look(&mut seen, "k", &w, now), None, "{used} at {now}");
                }
            }
        }
    }
    #[test]
    fn an_expired_reading_keeps_the_earlier_baseline() {
        let w = |used, resets_at| win(used, resets_at, 5 * 3600);
        for (next, told) in [(2.0, Turn::Fresh), (96.0, Turn::NearlyOut)] {
            let mut seen = HashMap::new();
            assert_eq!(look(&mut seen, "k", &w(95.0, 1000), 500), None);
            assert_eq!(look(&mut seen, "k", &w(95.0, 1000), 1100), None);
            assert_eq!(seen["k"], Baseline::Read(w(95.0, 1000)));
            assert_eq!(look(&mut seen, "k", &w(next, 19000), 1200), Some(told));
        }
    }
    #[test]
    fn says_it_once() {
        assert_eq!([turn(89.0, 91.0), turn(91.0, 95.0), turn(95.0, 89.0), turn(95.0, 0.0), turn(0.0, 10.0)], [Some(Turn::NearlyOut), None, None, Some(Turn::Fresh), None]);
    }
}
