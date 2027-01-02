//! Ranking for Start and Alt+Tab: accent-blind, forgiving, and fast enough to run on every key.

pub fn fold(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'ą' | 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'ć' | 'ç' | 'č' => 'c',
        'ę' | 'é' | 'è' | 'ê' | 'ë' | 'ě' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ł' => 'l',
        'ń' | 'ñ' | 'ň' => 'n',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o',
        'ś' | 'š' | 'ß' => 's',
        'ú' | 'ù' | 'û' | 'ü' | 'ů' => 'u',
        'ź' | 'ż' | 'ž' => 'z',
        'ý' | 'ÿ' => 'y',
        c => c,
    }
}

fn is_supported_mark(base: char, mark: char) -> bool {
    match base.to_ascii_lowercase() {
        'a' => matches!(mark, '\u{0300}' | '\u{0301}' | '\u{0302}' | '\u{0303}' | '\u{0308}' | '\u{030A}' | '\u{0328}'),
        'c' => matches!(mark, '\u{0301}' | '\u{030C}' | '\u{0327}'),
        'e' => matches!(mark, '\u{0300}' | '\u{0301}' | '\u{0302}' | '\u{0308}' | '\u{030C}' | '\u{0328}'),
        'i' => matches!(mark, '\u{0300}' | '\u{0301}' | '\u{0302}' | '\u{0308}'),
        'n' => matches!(mark, '\u{0301}' | '\u{0303}' | '\u{030C}'),
        'o' => matches!(mark, '\u{0300}' | '\u{0301}' | '\u{0302}' | '\u{0303}' | '\u{0308}'),
        's' => matches!(mark, '\u{0301}' | '\u{030C}'),
        'u' => matches!(mark, '\u{0300}' | '\u{0301}' | '\u{0302}' | '\u{0308}' | '\u{030A}'),
        'y' => matches!(mark, '\u{0301}' | '\u{0308}'),
        'z' => matches!(mark, '\u{0301}' | '\u{0307}' | '\u{030C}'),
        _ => false,
    }
}

fn for_each_normalized(s: &str, mut push: impl FnMut(char, char)) {
    let mut prev = None;
    for c in s.chars() {
        if matches!(prev, Some(base) if is_supported_mark(base, c)) {
            prev = None;
            continue;
        }
        push(c, fold(c));
        prev = Some(c);
    }
}

pub(crate) fn fold_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for_each_normalized(s, |_, f| out.push(f));
    out
}

/// Higher is better; `None` when `query` does not match. Every query word must match somewhere.
pub fn score(query: &str, name: &str) -> Option<i32> {
    let mut raw = Vec::with_capacity(name.len());
    let mut low = Vec::with_capacity(name.len());
    for_each_normalized(name, |c, f| {
        raw.push(c);
        low.push(f);
    });
    let start = |i: usize| {
        i == 0
            || !low[i - 1].is_alphanumeric()
            || (raw[i].is_uppercase() && raw[i - 1].is_lowercase())
            || (low[i].is_ascii_digit() && !low[i - 1].is_ascii_digit())
    };
    let mut total = 0;
    let mut any = false;
    for word in query.split_whitespace() {
        any = true;
        let mut q = Vec::with_capacity(word.len());
        for_each_normalized(word, |_, f| q.push(f));
        total += word_score(&q, &low, &start)?;
    }
    any.then_some(total - (low.len() as i32) / 4)
}

fn word_score(q: &[char], low: &[char], start: &dyn Fn(usize) -> bool) -> Option<i32> {
    let n = q.len();
    if n > low.len() {
        return None;
    }
    let mut best: Option<i32> = None;
    for i in 0..=low.len() - n {
        if low[i..i + n] == *q {
            let s = if i == 0 && n == low.len() {
                1000
            } else if i == 0 {
                800
            } else if start(i) {
                600
            } else {
                300 - i.min(40) as i32
            };
            best = best.max(Some(s + n as i32 * 4));
        }
    }
    if best.is_some() {
        return best;
    }
    // Initials: "vsc" finds Visual Studio Code.
    let initials: Vec<char> = (0..low.len()).filter(|&i| low[i].is_alphanumeric() && start(i)).map(|i| low[i]).collect();
    if n >= 2 && initials.starts_with(q) {
        return Some(500 + n as i32 * 4);
    }
    // Letters in order, starting at a word, without big holes.
    if n < 3 {
        return None;
    }
    (0..low.len())
        .filter(|&i| low[i] == q[0] && start(i))
        .filter_map(|s| {
            let (mut at, mut gaps) = (s, 0i32);
            for &c in &q[1..] {
                let next = low[at + 1..].iter().position(|&x| x == c)?;
                gaps += next as i32;
                at += next + 1;
            }
            (gaps <= n as i32).then_some(200 - gaps * 15)
        })
        .max()
}

/// `yt lofi` and friends. Returns the label and the address.
pub fn shortcut(query: &str) -> Option<(&'static str, String)> {
    let (key, rest) = query.trim().split_once(' ')?;
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    let (name, base) = match key.to_lowercase().as_str() {
        "yt" => ("YouTube", "https://www.youtube.com/results?search_query="),
        "gh" => ("GitHub", "https://github.com/search?q="),
        "wiki" | "w" => ("Wikipedia", "https://en.wikipedia.org/w/index.php?search="),
        "maps" => ("Google Maps", "https://www.google.com/maps/search/"),
        "so" => ("Stack Overflow", "https://stackoverflow.com/search?q="),
        "crates" => ("crates.io", "https://crates.io/search?q="),
        _ => return None,
    };
    Some((name, format!("{base}{}", encode(rest))))
}

pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `example.com/x` typed into search is an address, `file.txt` is not.
pub fn as_url(q: &str) -> Option<String> {
    let q = q.trim();
    if q.contains(char::is_whitespace) {
        return None;
    }
    if q.starts_with("https://") || q.starts_with("http://") {
        return (q.len() > 10).then(|| q.to_string());
    }
    let host = q.split('/').next()?;
    let tld = host.rsplit('.').next()?;
    let known = ["com", "org", "net", "io", "dev", "pl", "eu", "de", "uk", "app", "ai", "gg", "tv", "me", "co", "gov", "edu", "xyz", "rs"];
    (host.contains('.') && !host.starts_with('.') && known.contains(&tld)).then(|| format!("https://{q}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn best<'a>(q: &str, names: &[&'a str]) -> Option<&'a str> {
        names.iter().filter_map(|n| score(q, n).map(|s| (s, *n))).max_by_key(|x| x.0).map(|x| x.1)
    }
    #[test]
    fn supported_decomposed_latin_matches_precomposed_without_losing_word_starts() {
        for (nfc,nfd) in [("Café","Cafe\u{301}"),("Zółć","Zo\u{301}łc\u{301}"),("CaféBar 2","Cafe\u{301}Bar 2"),("École","E\u{301}cole"),("Żółć","Z\u{307}o\u{301}łc\u{301}")] {
            let expected=score(nfc,nfc);
            assert!(expected.is_some());
            assert_eq!(score(nfd,nfc),expected);
            assert_eq!(score(nfc,nfd),expected);
            assert_eq!(score(nfd,nfd),expected);
        }
        assert_eq!(score("CB", "Cafe\u{301}Bar"), score("CB", "CaféBar"));
        assert_eq!(score("2", "Cafe\u{301}2"), score("2", "Café2"));
        assert_eq!(score("", "Cafe\u{301}"),None);
        for value in ["α\u{301}","и\u{306}","क\u{301}","r\u{30c}","a\u{304}","\u{301}"] {
            let mut raw=String::new();for_each_normalized(value,|c,_|raw.push(c));assert_eq!(raw,value);
        }
    }
    #[test]
    fn ranks() {
        let apps = ["Visual Studio Code", "Discord", "Disk Cleanup", "Microsoft Edge", "Settings", "Źródło", "Paint 3D", "Notepad++", "Steam"];
        assert_eq!(best("disc", &apps), Some("Discord"));
        assert_eq!(best("vsc", &apps), Some("Visual Studio Code"));
        assert_eq!(best("code", &apps), Some("Visual Studio Code"));
        assert_eq!(best("zrodlo", &apps), Some("Źródło"));
        assert_eq!(best("edge mic", &apps), Some("Microsoft Edge"));
        assert_eq!(best("dscrd", &apps), Some("Discord"));
        assert_eq!(best("qqq", &apps), None);
        assert_eq!(best("", &apps), None);
        assert!(score("steam", "Steam") > score("steam", "Steam Support Center"));
    }
    #[test]
    fn urls_and_shortcuts() {
        assert_eq!(as_url("github.com/x").as_deref(), Some("https://github.com/x"));
        assert_eq!(as_url("notes.txt"), None);
        assert_eq!(as_url("hello world.com"), None);
        assert_eq!(shortcut("yt lo fi").unwrap().1, "https://www.youtube.com/results?search_query=lo%20fi");
        assert_eq!(encode("zażółć"), "za%C5%BC%C3%B3%C5%82%C4%87");
    }
}
