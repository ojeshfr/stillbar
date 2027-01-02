use smooth_core::stash::{Stash,StashKind,Sort};
#[test]
fn decomposed_and_precomposed_accents_match_in_stash() {
 let mut stash=Stash::default();
 stash.push(StashKind::Text("Cafe\u{0301} noir".into()),1,None);
 stash.push(StashKind::Text("Caf\u{00e9} noir".into()),2,None);
 stash.items[1].pinned=true;
 for query in ["cafe noir","caf\u{00e9} noir","cafe\u{0301} noir"] {
  assert_eq!(stash.find(query,Sort::Texts),[1,2],"{query}");
 }
}
#[test]
fn unsupported_combining_marks_and_filters_are_preserved(){
 let mut stash=Stash::default();
 stash.push(StashKind::Text("A\u{0301} x\u{0301}yz".into()),1,None);
 stash.push(StashKind::Files(vec!["C:/Cafe\u{0301} Noir.txt".into()]),2,None);
 assert!(stash.find("xyz",Sort::Texts).is_empty());
 assert_eq!(stash.find("x\u{0301}yz",Sort::Texts),[1]);
 assert_eq!(stash.find("cafe noir",Sort::Files),[2]);
 assert_eq!(stash.find("cafe noir",Sort::Texts),Vec::<u64>::new());
}
