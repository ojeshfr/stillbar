use smooth_core::feeds::weather;
#[test]
fn invalid_temperature_rows_are_not_reported_as_zero(){
 let w=weather(r#"{"current":{"time":"2027-01-01T01:00","temperature_2m":10,"weather_code":0},"hourly":{"time":["2027-01-01T01:00","2027-01-01T02:00"],"temperature_2m":[null,0],"weather_code":[0,0]},"daily":{"time":["2027-01-01","2027-01-02"],"temperature_2m_min":[null,-2],"temperature_2m_max":[4,6],"weather_code":[0,0]}}"#).unwrap();
 assert_eq!(w.hours.len(),1);assert_eq!(w.hours[0].1,0.0);assert_eq!(w.days.len(),1);assert_eq!(w.days[0].1,-2.0);
}

#[test]
fn invalid_hourly_and_daily_temperature_types_are_skipped(){
 let w=weather(r#"{"current":{"time":"2027-01-01T01:00","temperature_2m":10,"weather_code":0},"hourly":{"time":["2027-01-01T01:00","2027-01-01T02:00","2027-01-01T03:00","2027-01-01T04:00","2027-01-01T05:00"],"temperature_2m":["0",1e39,-2,4],"weather_code":[0,0,0,0,0]},"daily":{"time":["2027-01-01","2027-01-02","2027-01-03"],"temperature_2m_min":[0,-3,-2],"temperature_2m_max":[null,3,1e39],"weather_code":[0,0,0]}}"#).unwrap();
 assert_eq!(w.hours.iter().map(|h|(h.0,h.1)).collect::<Vec<_>>(),vec![(3,-2.0),(4,4.0)]);
 assert_eq!(w.days.len(),1);assert_eq!((w.days[0].1,w.days[0].2),(-3.0,3.0));
}