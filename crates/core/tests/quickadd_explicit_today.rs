use smooth_core::{date::Date,quickadd::parse};
#[test]
fn explicit_today_is_a_selected_date_not_an_unset_sentinel(){
 for today in [Date::new(2027,1,2),Date::new(2027,1,4)]{
  let item=parse("Call today about Monday",today).unwrap();
  assert_eq!(item.day,today);assert_eq!(item.title,"Call about Monday");
  let item=parse("Call today at 3 pm about Monday",today).unwrap();
  assert_eq!(item.day,today);assert_eq!(item.title,"Call about Monday");assert_eq!(item.minutes,Some(900));
  let item=parse("Call dzisiaj wtorek",today).unwrap();
  assert_eq!(item.day,today);assert_eq!(item.title,"Call wtorek");
 }
}
#[test]
fn first_other_date_and_default_are_preserved(){
 let today=Date::new(2027,1,2);
 let item=parse("Call tomorrow about Monday",today).unwrap();
 assert_eq!(item.day,today.add(1));assert_eq!(item.title,"Call about Monday");
 let item=parse("Call 15:30",today).unwrap();
 assert_eq!(item.day,today);assert_eq!(item.minutes,Some(930));
 assert!(parse("today",today).is_none());
}
