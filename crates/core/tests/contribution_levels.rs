use smooth_core::feeds::contributions;
#[test]
fn contribution_heatmap_level_is_bounded(){
 let rows=contributions(r#"<td id="a" data-date="2027-01-01" data-level="9"></td><td id="b" data-date="2027-01-02" data-level="4"></td>"#);
 assert_eq!(rows.len(),1);assert_eq!(rows[0].1,4);
}

#[test]
fn valid_ascending_dates_and_tooltip_counts_are_preserved(){
 let rows=contributions(r#"<tool-tip for="b">1,234 contributions</tool-tip><td id="b" data-date="2027-01-02" data-level="4"></td><td id="a" data-date="2027-01-01" data-level="0"></td><td data-date="2027-01-03" data-level="04"></td><td data-date="2027-01-04" data-level="nope"></td>"#);
 assert_eq!(rows.iter().map(|r|(r.1,r.2)).collect::<Vec<_>>(),vec![(0,0),(4,1234)]);
}