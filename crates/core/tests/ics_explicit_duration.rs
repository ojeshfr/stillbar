use smooth_core::{date::Date,ics::events};
fn parse(lines:&str)->Vec<smooth_core::ics::Event>{
 events(lines,Date::new(2027,1,2),Date::new(2027,1,5),&|t|t)
}
#[test]
fn explicit_duration_preserves_timed_and_multiday_events(){
 let got=parse("BEGIN:VEVENT\nUID:a\nSUMMARY:Timed\nDTSTART:20270102T093000\nDURATION:PT1H30M\nEND:VEVENT\nBEGIN:VEVENT\nUID:b\nSUMMARY:All day\nDTSTART;VALUE=DATE:20270102\nDURATION:P2D\nEND:VEVENT\n");
 assert_eq!(got.len(),2);
 for e in got{ assert_eq!(e.end-e.start,if e.all_day{2*86400}else{5400}); }
}
#[test]
fn duration_overlap_precedence_and_invalid_values(){
 let got=parse("BEGIN:VEVENT\nUID:spill\nSUMMARY:Spill\nDTSTART:20270101T230000\nDURATION:PT2H\nEND:VEVENT\nBEGIN:VEVENT\nUID:end\nSUMMARY:Explicit end\nDTSTART:20270102T090000\nDTEND:20270102T093000\nDURATION:PT2H\nEND:VEVENT\nBEGIN:VEVENT\nUID:invalid\nSUMMARY:Invalid\nDTSTART:20270102T120000\nDURATION:P1W2D\nEND:VEVENT\nBEGIN:VEVENT\nUID:day\nSUMMARY:Invalid day\nDTSTART;VALUE=DATE:20270102\nDURATION:PT1H\nEND:VEVENT\n");
 assert_eq!(got.len(),4);
 let length=|title|{let e=got.iter().find(|x|x.title==title).unwrap();e.end-e.start};
 assert_eq!(length("Spill"),7200);assert_eq!(length("Explicit end"),1800);assert_eq!(length("Invalid"),0);assert_eq!(length("Invalid day"),86400);
}
