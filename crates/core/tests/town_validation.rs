use smooth_core::feeds::towns;
#[test]
fn town_search_only_returns_valid_places(){
    let rows=towns(r#"{"results":[{"name":" ","latitude":27,"longitude":78},{"name":"Invalid Latitude","latitude":91,"longitude":0},{"name":"Tokyo","latitude":35,"longitude":139}]}"#);
    assert_eq!(rows.len(),1);
    assert_eq!(rows[0].name,"Tokyo");
}

#[test]
fn valid_coordinate_boundaries_are_not_discarded(){
    let rows=towns(r#"{"results":[{"name":"North","latitude":90,"longitude":180},{"name":"South","latitude":-90,"longitude":-180},{"name":"Zero","latitude":0,"longitude":0},{"name":"Bad Longitude","latitude":0,"longitude":181},{"name":"Wrong types","latitude":"0","longitude":0},{"latitude":1,"longitude":1}]}"#);
    assert_eq!(rows.iter().map(|r|r.name.as_str()).collect::<Vec<_>>(), vec!["North","South","Zero"]);
}