use smooth_core::{date::Date, quickadd::parse};
#[test]
fn split_meridiem_with_delimiters_matches_joined_form() {
    let today = Date::new(2027, 1, 1);
    for (text, minutes) in [("Dentist at 3 pm, tomorrow",900),("Meeting 9 AM; tomorrow",540),("Call at 12:30 pm, tomorrow",750),("Alarm at 12 am, tomorrow",0)] {
        let e = parse(text, today).unwrap();
        assert_eq!(e.minutes, Some(minutes), "{text}");
        assert_eq!(e.day, today.add(1));
        assert_eq!(e.title, text.split_whitespace().next().unwrap());
    }
}
#[test]
fn invalid_explicit_suffix_does_not_fall_back_to_24_hour_clock() {
    let today = Date::new(2027, 1, 1);
    for text in ["Dentist 13:00 pm", "Meeting 00:30 AM", "Call 23:59 pm,", "Alarm 9:90 am"] {
        let e = parse(text, today).unwrap();
        assert_eq!(e.minutes, None, "{text}");
        assert_eq!(e.title, text.trim_end_matches(','));
    }
}
#[test]
fn normal_clock_and_title_parsing_still_work() {
    let today = Date::new(2027, 1, 1);
    for (text, title, expected) in [("Call 3pm,", "Call", Some(900)), ("Meeting 13:00 tomorrow", "Meeting", Some(780)), ("Buy 2 tickets", "Buy 2 tickets",None), ("Dentysta jutro o 15:30", "Dentysta",Some(930)), ("Meeting 9 am", "Meeting",Some(540))] {
        let e = parse(text,today).unwrap();
        assert_eq!((e.title.as_str(),e.minutes),(title,expected),"{text}");
    }
}
#[test]
fn non_time_words_and_date_tokens_are_not_swallowed() {
    let today = Date::new(2027,1,1);
    for (text,title,day) in [("I am late tomorrow","I am late",today.add(1)),("Ask PM about budget","Ask PM about budget",today),("Meeting tomorrow am","Meeting am",today.add(1)),("Dentysta jutro pm","Dentysta pm",today.add(1))] {
        let e=parse(text,today).unwrap();
        assert_eq!((e.title.as_str(),e.day,e.minutes),(title,day,None));
    }
}
