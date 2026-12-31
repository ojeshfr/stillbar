use smooth_core::{date::Date,ics::events};

#[test]
fn calendar_properties_use_the_first_unquoted_colon() {
    let input = "BEGIN:VEVENT\r\nDTSTART:20270101T100000\r\nSUMMARY;ALTREP=\"https://example.com:443/meeting\":Planning: review\\, Q1\r\nLOCATION;X-NOTE=\"room:a;b,c\":Room: 4\r\nEND:VEVENT";
    let day = Date::new(2027,1,1);
    let entries=events(input,day,day.add(1),&|t|t);
    assert_eq!(entries.len(),1);
    assert_eq!(entries[0].title,"Planning: review, Q1");
    assert_eq!(entries[0].place,"Room: 4");
}

#[test]
fn ordinary_quotes_in_values_and_malformed_params_do_not_poison_next_property() {
    let input="BEGIN:VEVENT\nSUMMARY:Ordinary \"quote: x\nLOCATION;X-NOTE=\"broken:ignored\nLOCATION:Room: 5\nDTSTART:20270101T100000\nEND:VEVENT";
    let day=Date::new(2027,1,1);
    let entries=events(input,day,day.add(1),&|t|t);
    assert_eq!(entries.len(),1);
    assert_eq!(entries[0].title,"Ordinary \"quote: x");
    assert_eq!(entries[0].place,"Room: 5");
}
