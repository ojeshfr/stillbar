use smooth_core::{date::Date,ics::events};
#[test]
fn malformed_alarm_does_not_poison_following_event(){
 let input="BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20270101T100000\nSUMMARY:malformed\nBEGIN:VALARM\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:20270101T120000\nSUMMARY:valid\nEND:VEVENT\nEND:VCALENDAR";
 let out=events(input,Date::new(2027,1,1),Date::new(2027,1,2),&|t|t);
 assert!(out.iter().any(|e|e.title=="valid"),"actual {out:?}");
}
#[test]
fn well_formed_alarm_fields_are_ignored(){
 let input="BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20270101T100000\nSUMMARY:parent\nBEGIN:VALARM\nSUMMARY:alarm\nEND:VALARM\nEND:VEVENT\nEND:VCALENDAR";
 let out=events(input,Date::new(2027,1,1),Date::new(2027,1,2),&|t|t);
 assert_eq!(out.len(),1);assert_eq!(out[0].title,"parent");
}

#[test]
fn stray_end_and_unclosed_event_recover(){
 let day=Date::new(2027,1,1);
 let input="BEGIN:VEVENT\nSUMMARY:first\nEND:VALARM\nDTSTART:20270101T100000\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:unclosed\nBEGIN:VALARM\nBEGIN:VEVENT\nSUMMARY:second\nDTSTART:20270101T110000\nEND:VEVENT";
 let out=events(input,day,day.add(1),&|t|t);assert_eq!(out.iter().map(|e|e.title.as_str()).collect::<Vec<_>>(),["first","second"]);
}
#[test]
fn malformed_event_preserves_valid_recurrence_exception_and_cancellation(){
 let input="BEGIN:VEVENT\nSUMMARY:bad\nBEGIN:VALARM\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSUMMARY:repeat\nDTSTART:20270101T093000\nRRULE:FREQ=DAILY;COUNT=4\nEXDATE:20270102T093000\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20270103T093000\nSUMMARY:moved\nDTSTART:20270103T110000\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20270104T093000\nDTSTART:20270104T093000\nSTATUS:CANCELLED\nEND:VEVENT";
 let out=events(input,Date::new(2027,1,1),Date::new(2027,1,5),&|t|t);assert_eq!(out.iter().map(|e|e.title.as_str()).collect::<Vec<_>>(),["repeat","moved"]);
}
