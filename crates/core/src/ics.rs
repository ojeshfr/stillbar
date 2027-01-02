//! Reads calendars in iCalendar form and lists what happens between two days.
use crate::date::{Date, DAY};

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub title: String,
    pub place: String,
    /// Local seconds.
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
}

#[derive(Default, Clone)]
struct Raw {
    title: String,
    place: String,
    start: Option<(i64, bool)>,
    end: Option<i64>,
    duration: Option<Duration>,
    rule: String,
    skip: Vec<i64>,
    recurrence_id: Option<i64>,
    uid: String,
    cancelled: bool,
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push(' '),
                Some('\\') => out.push('\\'),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// `20261224T150000Z`, `20261224T150000`, `20261224`. Returns local seconds and "is a whole day".
fn stamp(v: &str, to_local: &dyn Fn(i64) -> i64) -> Option<(i64, bool)> {
    let b = v.as_bytes();
    let utc = match b.len() {
        8 => false,
        15 if b[8] == b'T' => false,
        16 if b[8] == b'T' && b[15] == b'Z' => true,
        _ => return None,
    };
    let n = |a: usize, c: usize| -> Option<i64> {
        let mut val = 0i64;
        for &ch in b.get(a..c)? {
            if !ch.is_ascii_digit() {
                return None;
            }
            val = val * 10 + (ch - b'0') as i64;
        }
        Some(val)
    };
    let d = Date::new(n(0, 4)? as i32, n(4, 6)? as u8, n(6, 8)? as u8);
    if !(1..=12).contains(&d.m) || d.d == 0 || d.d > d.month_len() {
        return None;
    }
    if b.len() == 8 {
        return Some((d.days() * DAY, true));
    }
    let (hh, mm, ss) = (n(9, 11)?, n(11, 13)?, n(13, 15)?);
    if hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    let t = d.days() * DAY + hh * 3600 + mm * 60 + ss;
    Some((if utc { to_local(t) } else { t }, false))
}

const MAX_DURATION_SECS: i64 = 366 * 100 * DAY;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Duration {
    secs: i64,
    whole_days: bool,
}

/// Positive RFC 5545 ┬º3.3.6 `dur-value`: `[+]P(nW | nD[T...] | T...)`.
/// Rejects negative values, mixed weeks, `Y`/date-`M`, empty/malformed syntax, zero, and overflow.
fn duration(v: &str) -> Option<Duration> {
    let b = v.as_bytes();
    let mut i = match b.first()? {
        b'+' => 1,
        b'P' => 0,
        _ => return None,
    };
    if b.get(i) != Some(&b'P') {
        return None;
    }
    i += 1;
    if i == b.len() {
        return None;
    }

    let read_num = |i: &mut usize| -> Option<i64> {
        let start = *i;
        let mut n = 0i64;
        while let Some(&ch) = b.get(*i) {
            if !ch.is_ascii_digit() {
                break;
            }
            n = n.checked_mul(10)?.checked_add((ch - b'0') as i64)?;
            *i += 1;
        }
        (*i > start).then_some(n)
    };

    let mut total = 0i64;
    let mut add = |n: i64, unit: i64| -> Option<()> {
        let part = n.checked_mul(unit)?;
        total = total.checked_add(part)?;
        (total <= MAX_DURATION_SECS).then_some(())
    };

    if b.get(i) != Some(&b'T') {
        let n = read_num(&mut i)?;
        match *b.get(i)? {
            b'W' => {
                i += 1;
                if i != b.len() {
                    return None;
                }
                add(n, 7 * DAY)?;
                return (total > 0).then_some(Duration { secs: total, whole_days: true });
            }
            b'D' => {
                i += 1;
                add(n, DAY)?;
                if i == b.len() {
                    return (total > 0).then_some(Duration { secs: total, whole_days: true });
                }
                if b.get(i) != Some(&b'T') {
                    return None;
                }
                i += 1;
            }
            _ => return None,
        }
    } else {
        i += 1;
    }

    if i == b.len() {
        return None;
    }
    let mut stage = 0u8; // 0: start, 1: after H (only M), 2: after M (only S), 3: after S (done)
    while i < b.len() {
        let n = read_num(&mut i)?;
        let unit = *b.get(i)?;
        i += 1;
        match (stage, unit) {
            (0, b'H') => {
                add(n, 3600)?;
                stage = 1;
            }
            (0 | 1, b'M') => {
                add(n, 60)?;
                stage = 2;
            }
            (0 | 2, b'S') => {
                add(n, 1)?;
                stage = 3;
            }
            _ => return None,
        }
    }

    (total > 0).then_some(Duration { secs: total, whole_days: false })
}

/// Everything touching `from..to` (days, `to` excluded). `to_local` turns UTC seconds into local ones.
pub fn events(text: &str, from: Date, to: Date, to_local: &dyn Fn(i64) -> i64) -> Vec<Event> {
    let unfolded = text.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    let mut raws: Vec<Raw> = Vec::new();
    let mut cur: Option<Raw> = None;
    let mut nested = 0usize;
    for line in unfolded.lines() {
        let mut quoted = false;
        let Some((head, val)) = line.bytes().enumerate().find_map(|(i, b)| match b {
            b'"' => {
                quoted = !quoted;
                None
            }
            b':' if !quoted => Some((&line[..i], &line[i + 1..])),
            _ => None,
        }) else {
            continue;
        };
        let name = head.split(';').next().unwrap_or("").to_ascii_uppercase();
        match (name.as_str(), val) {
            ("BEGIN", "VEVENT") => {
                cur = Some(Raw::default());
                nested = 0;
            }
            ("END", "VEVENT") => {
                raws.extend(cur.take());
                nested = 0;
            }
            ("BEGIN", _) if cur.is_some() => nested = nested.saturating_add(1),
            ("END", _) if cur.is_some() => nested = nested.saturating_sub(1),
            _ => {}
        }
        let Some(r) = cur.as_mut().filter(|_| nested == 0) else { continue };
        match name.as_str() {
            "SUMMARY" => r.title = unescape(val),
            "LOCATION" => r.place = unescape(val),
            "DTSTART" => r.start = stamp(val, to_local),
            "DTEND" => r.end = stamp(val, to_local).map(|s| s.0),
            "DURATION" => r.duration = duration(val),
            "RRULE" => r.rule = val.to_string(),
            "EXDATE" => r.skip.extend(val.split(',').filter_map(|v| stamp(v, to_local)).map(|s| s.0)),
            "RECURRENCE-ID" => r.recurrence_id = stamp(val, to_local).map(|s| s.0),
            "UID" => r.uid = val.to_string(),
            "STATUS" => r.cancelled = val.eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }
    let moved: Vec<(String, i64)> = raws.iter().filter_map(|r| r.recurrence_id.map(|t| (r.uid.clone(), t))).collect();
    let (lo, hi) = (from.days() * DAY, to.days() * DAY);
    let mut out = Vec::new();
    for r in &raws {
        let Some((start, all_day)) = r.start else { continue };
        if r.cancelled {
            continue;
        }
        let len = match r.end {
            Some(end) => end.saturating_sub(start).max(0),
            None => r
                .duration
                .filter(|d| !all_day || d.whole_days)
                .map(|d| d.secs)
                .unwrap_or(if all_day { DAY } else { 0 }),
        };
        let mut push = |s: i64| {
            let Some(end) = s.checked_add(len) else { return };
            let gone = r.skip.contains(&s) || r.recurrence_id.is_none() && moved.iter().any(|m| m.0 == r.uid && m.1 == s);
            if !gone && s < hi && (end > lo || s >= lo) {
                out.push(Event { title: r.title.clone(), place: r.place.clone(), start: s, end, all_day });
            }
        };
        if r.rule.is_empty() || r.recurrence_id.is_some() {
            push(start);
        } else {
            repeat(&r.rule, start, lo.saturating_sub(len), hi, to_local, &mut push);
        }
    }
    out.sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
    out
}

fn repeat(rule: &str, start: i64, lo: i64, hi: i64, to_local: &dyn Fn(i64) -> i64, push: &mut dyn FnMut(i64)) {
    let get = |k: &str| rule.split(';').find_map(|p| p.split_once('=').filter(|x| x.0 == k).map(|x| x.1));
    let step = get("INTERVAL").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1).max(1);
    let mut left = get("COUNT").and_then(|v| v.parse::<i64>().ok()).unwrap_or(i64::MAX);
    let until = get("UNTIL").and_then(|v| stamp(v, to_local)).map(|(t, day)| if day { t + DAY - 1 } else { t }).unwrap_or(i64::MAX);
    let (d0, tod) = (Date::of(start), start.rem_euclid(DAY));
    let names = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
    let wkst = get("WKST").and_then(|s| names.iter().position(|n| *n == s)).unwrap_or(0);
    let by: Vec<(i64, usize)> = get("BYDAY")
        .map(|v| {
            v.split(',')
                .filter_map(|x| {
                    let (n, d) = x.split_at_checked(x.len().checked_sub(2)?)?;
                    Some((n.parse().unwrap_or(0), names.iter().position(|m| *m == d)?))
                })
                .collect()
        })
        .unwrap_or_default();
    let places: Vec<i64> = get("BYSETPOS").map(|v| v.split(',').filter_map(|n| n.parse().ok()).collect()).unwrap_or_default();
    let month_days: Option<Vec<i64>> = get("BYMONTHDAY").map(|v| {
        let mut d: Vec<i64> = v
            .split(',')
            .filter_map(|n| n.parse::<i64>().ok())
            .filter(|&n| matches!(n, -31..=-1 | 1..=31))
            .collect();
        d.sort();
        d.dedup();
        d
    });
    let freq = get("FREQ").unwrap_or("");
    let max_day = Date::new(9999, 12, 31).days();
    let days_left = max_day - d0.days();
    let max_k = match freq {
        "DAILY" => days_left,
        "WEEKLY" if by.is_empty() => days_left / 7,
        "WEEKLY" => (days_left + ((d0.weekday() + 7 - wkst) % 7) as i64) / 7,
        "MONTHLY" => (9999 - i64::from(d0.y)) * 12 + (12 - i64::from(d0.m)),
        "YEARLY" => 9999 - i64::from(d0.y),
        _ => 0,
    };
    let mut emit = |d: Date| -> bool {
        if d.y > 9999 { return false }
        let t = d.days() * DAY + tod;
        if t < start {
            return true;
        }
        if t > until || t >= hi || left <= 0 {
            return false;
        }
        left -= 1;
        if t >= lo {
            push(t);
        }
        left > 0
    };
    // Bounded: 200 years of daily events.
    for i in 0..73_000i64 {
        let Some(k) = i.checked_mul(step) else { break };
        if k > max_k { break }
        let go = match freq {
            "DAILY" => emit(d0.add(k)),
            "WEEKLY" if by.is_empty() => emit(d0.add(7 * k)),
            "WEEKLY" => {
                let off = (d0.weekday() + 7 - wkst) % 7;
                let start_wk = d0.add(7 * k - off as i64);
                let mut days: Vec<usize> = by.iter().map(|b| (b.1 + 7 - wkst) % 7).collect();
                days.sort();
                days.dedup();
                days.into_iter().all(|w| emit(start_wk.add(w as i64)))
            }
            "MONTHLY" => {
                let first = Date { d: 1, ..d0 }.add_months(k as i32);
                if month_days.is_none() && by.is_empty() {
                    let d = Date { d: d0.d, ..first };
                    if d.d <= first.month_len() {
                        emit(d)
                    } else {
                        first.days() * DAY < hi
                    }
                } else if matches!(month_days.as_deref(), Some([])) || first.days() * DAY >= hi || first.days() * DAY > until {
                    false
                } else {
                    let len = first.month_len() as i64;
                    let weekday = first.weekday();
                    // Visit each matching date once, in order, before applying BYSETPOS, COUNT, and UNTIL.
                    let days: Vec<i64> = (0..len)
                        .filter(|&day| {
                            let md_ok = match month_days.as_deref() {
                                Some(md) => md.contains(&(day + 1)) || md.contains(&(day - len)),
                                None => true,
                            };
                            if !md_ok {
                                return false;
                            }
                            if by.is_empty() {
                                return true;
                            }
                            let w = (weekday + day as usize) % 7;
                            let nth = day / 7 + 1;
                            let from_end = -((len - 1 - day) / 7 + 1);
                            by.iter().any(|&(n, weekday)| w == weekday && (n == 0 || n == nth || n == from_end))
                        })
                        .collect();
                    // "The second Tuesday" is `BYDAY=TU;BYSETPOS=2` in some programs, "the last working day" in all of them.
                    let n = days.len() as i64;
                    days.iter().zip(1..).all(|(&day, i)| if places.is_empty() || places.contains(&i) || places.contains(&(i - n - 1)) { emit(first.add(day)) } else { true })
                }
            }
            "YEARLY" => {
                let d = Date { y: d0.y + k as i32, ..d0 };
                if d.d <= d.month_len() {
                    emit(d)
                } else {
                    true
                }
            }
            _ => {
                emit(d0);
                false
            }
        };
        if !go {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(body: &str, from: Date, days: i64) -> Vec<(String, String)> {
        let t = format!("BEGIN:VCALENDAR\r\n{}\r\nEND:VCALENDAR", body.replace('\n', "\r\n"));
        events(&t, from, from.add(days), &|u| u + 3600).into_iter().map(|e| (e.title, format!("{} {}", Date::of(e.start).key(), crate::date::clock(crate::date::minutes(e.start), true)))).collect()
    }
    #[test]
    fn monthly_monthdays_support_positive_negative_intersections_and_count() {
        let days = |rule: &str, start: &str, extra: &str| list(&format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:{start}\nRRULE:{rule}\n{extra}\nEND:VEVENT"), Date::new(2027,1,1), 160).into_iter().map(|x| x.1.split(' ').next().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(days("FREQ=MONTHLY;BYMONTHDAY=1,-1;COUNT=6", "20270101T090000", ""), ["2027-01-01","2027-01-31","2027-02-01","2027-02-28","2027-03-01","2027-03-31"]);
        assert_eq!(days("FREQ=MONTHLY;BYMONTHDAY=-1;COUNT=3", "20270131T090000", ""), ["2027-01-31","2027-02-28","2027-03-31"]);
        assert_eq!(days("FREQ=MONTHLY;BYMONTHDAY=31,-1;COUNT=3", "20270131T090000", ""), ["2027-01-31","2027-02-28","2027-03-31"]);
        assert_eq!(days("FREQ=MONTHLY;BYMONTHDAY=1,-1;BYSETPOS=-1;COUNT=3", "20270131T090000", ""), ["2027-01-31","2027-02-28","2027-03-31"]);
        assert_eq!(days("FREQ=MONTHLY;BYMONTHDAY=1,2,3;BYDAY=MO;COUNT=3", "20270201T090000", ""), ["2027-02-01","2027-03-01","2027-05-03"]);
        assert_eq!(days("FREQ=MONTHLY;BYMONTHDAY=-1;COUNT=3", "20270131T090000", "EXDATE:20270228T090000"), ["2027-01-31","2027-03-31"]);
        assert!(days("FREQ=MONTHLY;BYMONTHDAY=0,99,-99,invalid", "20270101T090000", "").is_empty());
    }
    #[test]
    fn malformed_stamp_does_not_create_an_event() {
        for invalid in ["20261224oops", "20261224T", "20261224X123000", "20261224T246000", "20261224T126000", "20261224T125061", "20261224T123000junk", "20261224T123000ZZ", "20261224+123000", "+0261224", "20261224T+13000", "20261224t123000", "20261224T123000z", "20260229", "20261224T12300\u{0660}"] {
            assert!(stamp(invalid, &|u| u).is_none(), "{invalid}");
        }
        assert_eq!(stamp("20261224", &|u| u).unwrap().1, true);
        assert_eq!(stamp("20261224T125959", &|u| u).unwrap().1, false);
        assert_eq!(stamp("20261224T125959Z", &|u| u + 3600).unwrap().0, stamp("20261224T125959", &|u| u).unwrap().0 + 3600);
        assert_eq!(stamp("20261231T235960Z", &|u| u).unwrap().0, Date::new(2027, 1, 1).days() * DAY);
        assert!(list("BEGIN:VEVENT\nSUMMARY:Bad\nDTSTART:20261224oops\nEND:VEVENT", Date::new(2026, 12, 24), 1).is_empty());
    }

    #[test]
    fn escaped_backslashes_are_decoded_only_once() {
        assert_eq!(unescape(r"C:\\new"), r"C:\new");
        assert_eq!(unescape(r"one\nnext\Nlast"), "one next last");
        assert_eq!(unescape(r"Design\, rev\; ok"), "Design, rev; ok");
        assert_eq!(unescape(r"\\,\\;\\N"), r"\,\;\N");
        assert_eq!(unescape(r"trailing\"), r"trailing\");
        assert_eq!(unescape(r"\t\:"), r"\t\:");
        let raw = r"BEGIN:VEVENT
SUMMARY:C:\\new\, notes\nBring laptop
LOCATION:Room 4\; C:\\New
DTSTART:20261224T100000
END:VEVENT";
        let day = Date::new(2026, 12, 24);
        let result = events(raw, day, day.add(1), &|u| u);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].title, r"C:\new, notes Bring laptop");
        assert_eq!(result[0].place, r"Room 4; C:\New");
    }

    #[test]
    fn single_folded_and_utc() {
        let r = list("BEGIN:VEVENT\nSUMMARY:Design\\, rev\n iew\nDTSTART:20261224T130000Z\nDTEND:20261224T140000Z\nBEGIN:VALARM\nSUMMARY:no\nEND:VALARM\nEND:VEVENT", Date::new(2026, 12, 24), 1);
        assert_eq!(r, [("Design, review".to_string(), "2026-12-24 14:00".to_string())]);
    }
    #[test]
    fn weekly_interval_respects_explicit_week_start() {
        let r = list("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20270105T090000\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;WKST=SU;COUNT=3\nEND:VEVENT", Date::new(2027, 1, 1), 40);
        assert_eq!(r.iter().map(|x|x.1.as_str()).collect::<Vec<_>>(), ["2027-01-05 9:00", "2027-01-17 9:00", "2027-01-19 9:00"]);
        let start=Date::new(2027,1,1);
        let dates=|rule:&str| list(&format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20270105T090000\nRRULE:{rule}\nEND:VEVENT"),start,40).into_iter().map(|x|x.1).collect::<Vec<_>>();
        for suffix in ["", ";WKST=MO", ";WKST=XX"] {
            assert_eq!(dates(&format!("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;COUNT=3{suffix}")), ["2027-01-05 9:00", "2027-01-10 9:00", "2027-01-19 9:00"]);
        }
        assert_eq!(dates("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU,TU;WKST=SU;COUNT=3"), ["2027-01-05 9:00", "2027-01-17 9:00", "2027-01-19 9:00"]);
        assert_eq!(dates("FREQ=WEEKLY;INTERVAL=2;WKST=SU;COUNT=3"), ["2027-01-05 9:00", "2027-01-19 9:00", "2027-02-02 9:00"]);
        assert_eq!(dates("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;WKST=SU;UNTIL=20270118T235959"), ["2027-01-05 9:00", "2027-01-17 9:00"]);
    }
    #[test]
    fn weekly_with_exceptions_and_moves() {
        let r = list(
            "BEGIN:VEVENT\nUID:a\nSUMMARY:Standup\nDTSTART;TZID=Europe/Warsaw:20261130T093000\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR\nEXDATE;TZID=Europe/Warsaw:20261225T093000\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20261223T093000\nSUMMARY:Standup late\nDTSTART:20261223T110000\nEND:VEVENT",
            Date::new(2026, 12, 21), 7);
        assert_eq!(r.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["2026-12-21 9:30", "2026-12-23 11:00"]);
    }
    #[test]
    fn oversized_recurrence_interval_does_not_overflow() {
        for freq in ["DAILY","WEEKLY","MONTHLY","YEARLY"] {
            for interval in [i64::MAX, i64::MAX / 7 + 1, 4_294_967_296, 4_294_967_297] {
                let r=list(&format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20270105T090000\nRRULE:FREQ={freq};INTERVAL={interval};COUNT=3\nEND:VEVENT"),Date::new(2027,1,1),40);
                assert_eq!(r.iter().map(|x|x.1.as_str()).collect::<Vec<_>>(),["2027-01-05 9:00"],"{freq} {interval}");
            }
        }
        let r=list("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20270105T090000\nRRULE:FREQ=WEEKLY;BYDAY=MO,TU;INTERVAL=9223372036854775807;COUNT=3\nEND:VEVENT",Date::new(2027,1,1),40);
        assert_eq!(r.iter().map(|x|x.1.as_str()).collect::<Vec<_>>(),["2027-01-05 9:00"]);
    }
    #[test]
    fn rules() {
        let one =
            |rule: &str, start: &str, from: Date, days| list(&format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:{start}\nRRULE:{rule}\nEND:VEVENT"), from, days).into_iter().map(|x| x.1).collect::<Vec<_>>();
        assert_eq!(one("FREQ=DAILY;COUNT=3", "20261224T100000", Date::new(2026, 12, 20), 30).len(), 3);
        assert_eq!(one("FREQ=DAILY;INTERVAL=2;UNTIL=20261230", "20261224T100000", Date::new(2026, 12, 20), 30).len(), 4);
        assert_eq!(one("FREQ=MONTHLY;BYDAY=-1FR", "20261127T100000", Date::new(2026, 12, 1), 31), ["2026-12-25 10:00"]);
        assert_eq!(one("FREQ=MONTHLY;BYDAY=2TU", "20261110T100000", Date::new(2026, 12, 1), 31), ["2026-12-08 10:00"]);
        assert_eq!(one("FREQ=MONTHLY", "20260131T100000", Date::new(2026, 3, 1), 31), ["2026-03-31 10:00"]);
        assert_eq!(one("FREQ=YEARLY", "19900315", Date::new(2027, 3, 1), 31), ["2027-03-15 0:00"]);
        assert_eq!(one("FREQ=SECONDLY", "20261224T100000", Date::new(2026, 12, 24), 1).len(), 1);
    }
    #[test]
    fn monthly_plain_weekdays_include_every_match() {
        let r = list("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20261207T090000\nRRULE:FREQ=MONTHLY;BYDAY=MO;COUNT=5\nEND:VEVENT", Date::new(2026, 12, 1), 50);
        assert_eq!(r.iter().map(|e| e.1.as_str()).collect::<Vec<_>>(), ["2026-12-07 9:00", "2026-12-14 9:00", "2026-12-21 9:00", "2026-12-28 9:00", "2027-01-04 9:00",]);
    }
    #[test]
    fn monthly_weekdays_are_counted_in_date_order() {
        let r = list("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20261207T090000\nRRULE:FREQ=MONTHLY;BYDAY=-1FR,1MO;COUNT=3\nEND:VEVENT", Date::new(2026, 12, 1), 62);
        assert_eq!(r.iter().map(|e| e.1.as_str()).collect::<Vec<_>>(), ["2026-12-07 9:00", "2026-12-25 9:00", "2027-01-04 9:00"]);
    }
    #[test]
    fn monthly_overlapping_weekdays_count_once() {
        let r = list("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20260803T090000\nRRULE:FREQ=MONTHLY;BYDAY=1MO,-5MO;COUNT=3\nEXDATE:20260907T090000\nEND:VEVENT", Date::new(2026, 8, 1), 92);
        assert_eq!(r.iter().map(|e| e.1.as_str()).collect::<Vec<_>>(), ["2026-08-03 9:00", "2026-10-05 9:00"]);
    }
    #[test]
    fn monthly_weekdays_respect_start_and_until() {
        let r = list("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20261209T090000\nRRULE:FREQ=MONTHLY;BYDAY=WE,MO;UNTIL=20270104T090000\nEND:VEVENT", Date::new(2026, 12, 1), 45);
        assert_eq!(
            r.iter().map(|e| e.1.as_str()).collect::<Vec<_>>(),
            ["2026-12-09 9:00", "2026-12-14 9:00", "2026-12-16 9:00", "2026-12-21 9:00", "2026-12-23 9:00", "2026-12-28 9:00", "2026-12-30 9:00", "2027-01-04 9:00",]
        );
    }
    #[test]
    fn monthly_places_among_the_weekdays() {
        let days = |rule: &str| {
            let r = list(&format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20261201T090000\nRRULE:FREQ=MONTHLY;{rule}\nEND:VEVENT"), Date::new(2026, 12, 1), 62);
            r.into_iter().map(|e| e.1.split(' ').next().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(days("BYDAY=TU;BYSETPOS=2"), ["2026-12-08", "2027-01-12"], "the second Tuesday");
        assert_eq!(days("BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1"), ["2026-12-31", "2027-01-29"], "the last working day");
        assert_eq!(days("BYDAY=SA,SU;BYSETPOS=1,-1;COUNT=3"), ["2026-12-05", "2026-12-27", "2027-01-02"]);
    }
    #[test]
    fn garbage_is_harmless() {
        assert!(events("BEGIN:VEVENT\nDTSTART:2026\nDTSTART:ąąąąąąąąąąąą\nRRULE:FREQ=WEEKLY;BYDAY=X\nRRULE:FREQ=WEEKLY;BYDAY=€\nEND:VEVENT", Date::new(2026, 1, 1), Date::new(2026, 2, 1), &|x| x)
            .is_empty());
    }
}
