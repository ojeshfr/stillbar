//! "Dentist tomorrow 3pm" / "Dentysta jutro 15:30" → a title, a day and maybe a time.
use crate::date::Date;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    pub day: Date,
    /// Minutes after midnight. `None` means a thing to do, not an appointment.
    pub minutes: Option<i64>,
}

const DAYS: [&[&str]; 7] = [
    &["monday", "mon", "poniedziałek", "poniedzialek", "pon"],
    &["tuesday", "tue", "wtorek", "wt"],
    &["wednesday", "wed", "środa", "środę", "sroda", "srode", "śr"],
    &["thursday", "thu", "czwartek", "czw"],
    &["friday", "fri", "piątek", "piatek", "pt"],
    &["saturday", "sat", "sobota", "sobotę", "sobote", "sob"],
    &["sunday", "sun", "niedziela", "niedzielę", "niedziele", "nd"],
];

fn time(tok: &str) -> Option<i64> {
    let t = tok.to_lowercase();
    let (body, pm) = if let Some(b) = t.strip_suffix("pm") {
        (b, Some(true))
    } else if let Some(b) = t.strip_suffix("am") {
        (b, Some(false))
    } else {
        (t.as_str(), None)
    };
    let (hs, ms) = match body.split_once([':', '.']) {
        Some((h, m)) => (h, Some(m)),
        None if pm.is_some() => (body, None),
        None => return None,
    };
    if !(1..=2).contains(&hs.len()) || !hs.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let h = hs.parse::<i64>().ok()?;
    let m = match ms {
        Some(m) if m.len() == 2 && m.bytes().all(|b| b.is_ascii_digit()) => m.parse::<i64>().ok()?,
        Some(_) => return None,
        None => 0,
    };
    let h = match pm {
        Some(p) if (1..=12).contains(&h) => h % 12 + if p { 12 } else { 0 },
        Some(_) => return None,
        None => h,
    };
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

pub fn parse(text: &str, today: Date) -> Option<Entry> {
    let mut day = None;
    let mut minutes = None;
    let mut words: Vec<&str> = Vec::new();
    let toks: Vec<&str> = text.split_whitespace().collect();
    let mut i = 0;
    while i < toks.len() {
        let raw = toks[i];
        let low = raw.trim_matches([',', ';']).to_lowercase();
        i += 1;
        if minutes.is_none() {
            // "3 pm"
            let mut invalid_meridiem = None;
            if let Some(next_raw) = toks.get(i).copied() {
                let next = next_raw.trim_matches([',', ';']).to_lowercase();
                if next == "pm" || next == "am" {
                    if let Some(m) = time(&format!("{low}{next}")) {
                        minutes = Some(m);
                        i += 1;
                        drop_joiner(&mut words);
                        continue;
                    }
                    invalid_meridiem = Some(next_raw);
                }
            }
            if let Some(m) = time(&low) {
                if let Some(next_raw) = invalid_meridiem {
                    words.push(raw);
                    words.push(next_raw);
                    i += 1;
                } else {
                    minutes = Some(m);
                    drop_joiner(&mut words);
                }
                continue;
            }
        }
        if day.is_none() {
            let hit = match low.as_str() {
                "today" | "dzisiaj" | "dziś" | "dzis" => Some(today),
                "tomorrow" | "jutro" => Some(today.add(1)),
                "pojutrze" => Some(today.add(2)),
                _ => DAYS.iter().position(|n| n.contains(&low.as_str())).map(|wd| {
                    let ahead = (wd as i64 - today.weekday() as i64).rem_euclid(7);
                    today.add(if ahead == 0 { 7 } else { ahead })
                }),
            };
            if let Some(d) = hit {
                day = Some(d);
                drop_joiner(&mut words);
                continue;
            }
        }
        words.push(raw);
    }
    let title = words.join(" ").trim_matches([',', ' ']).to_string();
    (!title.is_empty()).then_some(Entry { title, day: day.unwrap_or(today), minutes })
}

fn drop_joiner(words: &mut Vec<&str>) {
    if words.last().is_some_and(|w| ["at", "on", "o", "w", "we", "na", "@"].contains(&w.to_lowercase().as_str())) {
        words.pop();
    }
}

/// `25`, `10m`, `1h 30m`, `90s`, `1:30` → seconds.
pub fn duration(text: &str) -> Option<i64> {
    let t = text.trim().to_lowercase();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if digits(&t) {
        let m = t.parse::<i64>().ok()?;
        return (1..=1440).contains(&m).then(|| m * 60);
    }
    if let Some((m, s)) = t.split_once(':') {
        let (m, s) = (m.trim(), s.trim());
        if !digits(m) || !digits(s) { return None; }
        let (m, s) = (m.parse::<i64>().ok()?, s.parse::<i64>().ok()?);
        if s >= 60 { return None; }
        let v = m.checked_mul(60)?.checked_add(s)?;
        return (v > 0 && v <= DAY_MAX).then_some(v);
    }
    let (mut total, mut num) = (0i64, String::new());
    let mut unit = String::new();
    let mut flush = |num: &mut String, unit: &mut String| -> Option<()> {
        if num.is_empty() && unit.is_empty() {
            return Some(());
        }
        let k = match unit.as_str() {
            "h" | "hr" | "hour" | "hours" | "godz" | "g" => 3600,
            "m" | "min" | "mins" | "minutes" | "minut" => 60,
            "s" | "sec" | "secs" | "sek" => 1,
            _ => return None,
        };
        total = total.checked_add(num.parse::<i64>().ok()?.checked_mul(k)?)?;
        num.clear();
        unit.clear();
        Some(())
    };
    let mut spaced = false;
    for c in t.chars() {
        if c.is_ascii_digit() {
            if !unit.is_empty() {
                flush(&mut num, &mut unit)?;
            } else if spaced && !num.is_empty() {
                return None;
            }
            num.push(c);
            spaced = false;
        } else if c.is_ascii_alphabetic() {
            if num.is_empty() || (spaced && !unit.is_empty()) {
                return None;
            }
            unit.push(c);
            spaced = false;
        } else if c.is_whitespace() {
            spaced = true;
        } else {
            return None;
        }
    }
    flush(&mut num, &mut unit)?;
    (total > 0 && total <= DAY_MAX).then_some(total)
}
const DAY_MAX: i64 = 86_400;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_clock_tokens_stay_in_task_titles() {
        let day = Date::new(2027, 1, 1);
        for token in ["9:+5", "+9:05", "-0:30", "+9am", "009:05", "9:5", "9:60", "24:00", "13pm"] {
            let title = format!("Dentist {token}");
            let entry = parse(&title, day).unwrap();
            assert_eq!((entry.title, entry.minutes), (title, None), "{token}");
        }
        for (token, minutes) in [("00:00",0),("9.05",545),("3pm",900),("12am",0),("12:30pm",750),("23:59",1439),("09AM",540)] {
            let entry = parse(&format!("Dentist {token}"), day).unwrap();
            assert_eq!((entry.title, entry.minutes), ("Dentist".into(), Some(minutes)), "{token}");
        }
    }
    #[test]
    fn understands() {
        let t = Date::new(2026, 12, 24); // Thursday
        let p = |s: &str| parse(s, t).map(|e| (e.title, e.day, e.minutes));
        assert_eq!(p("Dentist 3pm"), Some(("Dentist".into(), t, Some(900))));
        assert_eq!(p("Dentist at 3 pm tomorrow"), Some(("Dentist".into(), t.add(1), Some(900))));
        assert_eq!(p("Dentysta jutro o 15:30"), Some(("Dentysta".into(), t.add(1), Some(930))));
        assert_eq!(p("Call Sam on Friday"), Some(("Call Sam".into(), t.add(1), None)));
        assert_eq!(p("Obiad w czwartek 12.00"), Some(("Obiad".into(), t.add(7), Some(720))));
        assert_eq!(p("Buy 2 tickets"), Some(("Buy 2 tickets".into(), t, None)));
        assert_eq!(p("15:00"), None);
        assert_eq!(p("  "), None);
    }
    #[test]
    fn invalid_duration_separators_are_not_silently_ignored() {
        for s in ["1.5h", "-5m", "1:90", "2-5m", "1 5m", "1: -10", "1h!30m", "+5", "5 m in", "1:60", "1:2:3", "1440:01"] {
            assert_eq!(duration(s), None, "{s}");
        }
        for (s, expected) in [("1h30m",5400),("1h 30m",5400),("90s",90),("1:30",90),("5 min",300)] {
            assert_eq!(duration(s),Some(expected),"{s}");
        }
    }
    #[test]
    fn durations() {
        for (s, v) in [("25", 1500), ("10m", 600), ("1h 30m", 5400), ("1h30", 0), ("90s", 90), ("1:30", 90), ("5 min", 300), ("0", 0), ("abc", 0), ("99999999999999999999h", 0)] {
            assert_eq!(duration(s).unwrap_or(0), v, "{s}");
        }
    }
}
