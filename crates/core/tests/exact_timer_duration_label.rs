use smooth_core::date::{exact, span};
#[test]
fn timer_label_keeps_seconds_above_one_hour(){
    assert_eq!(exact(3601),"1h 1s");
    assert_eq!(exact(3630),"1h 30s");
    assert_eq!(exact(3661),"1h 1m 1s");
    assert_eq!(exact(86399),"23h 59m 59s");
}
#[test]
fn exact_whole_units_and_rounded_summary_unchanged(){
    assert_eq!(exact(0),"0m");
    assert_eq!(exact(-1),"0m");
    assert_eq!(exact(90),"1m 30s");
    assert_eq!(exact(120),"2m");
    assert_eq!(exact(90061),"1d 1h 1m 1s");
    assert_eq!(exact(i64::MAX),"106751991167300d 15h 30m 7s");
    assert_eq!(exact(3600),"1h 0m");
    assert_eq!(exact(86400),"1d 0h");
    assert_eq!(span(3630),"1h 1m");
}
