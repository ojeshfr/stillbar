use smooth_core::feeds::weather;
fn payload(temp: Option<serde_json::Value>) -> String {
    let mut v=serde_json::json!({"current":{"time":"2027-01-01T01:00","weather_code":0,"is_day":0,"apparent_temperature":10,"wind_speed_10m":2,"relative_humidity_2m":50},"hourly":{"time":[]},"daily":{"time":[]}});
    if let Some(t)=temp {v["current"]["temperature_2m"]=t;}
    v.to_string()
}
#[test]
fn missing_current_temperature_is_not_zero(){
    for bad in [None, Some(serde_json::Value::Null), Some(serde_json::json!("0")), Some(serde_json::json!(1e39))] {
        assert!(weather(&payload(bad)).is_none());
    }
    for valid in [0.0,-3.5,12.5] {
        assert_eq!(weather(&payload(Some(serde_json::json!(valid)))).unwrap().temp,valid as f32);
    }
}
