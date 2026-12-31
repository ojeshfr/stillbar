use smooth_core::date::Date;
#[test]
fn civil_date_requires_exact_iso_shape(){
 for invalid in ["2027-01-01junk","2027-1-01","2027-01-01T00:00:00Z","+2027-01-01"] {assert!(Date::parse(invalid).is_none(),"accepted {invalid}");}
 assert_eq!(Date::parse("2024-02-29"),Some(Date::new(2024,2,29)));
}

#[test]
fn civil_date_keeps_leap_and_year_boundaries(){
 for valid in ["0000-02-29","2000-02-29","9999-12-31","2027-01-01"] {assert!(Date::parse(valid).is_some(),"rejected {valid}");}
 for invalid in ["1900-02-29","2027-02-29","2027-00-01","2027-13-01","2027-01-00","2027-01-32","2027-01-1","2027-01-01 ","２０２７-０１-０１"] {assert!(Date::parse(invalid).is_none(),"accepted {invalid}");}
}