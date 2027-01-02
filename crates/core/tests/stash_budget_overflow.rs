use smooth_core::stash::{Picture, Stash, StashKind};
fn image(name: &str) -> StashKind { StashKind::Image(name.into()) }
fn picture(bytes: u64) -> Option<Picture> { Some(Picture { w: 8, h: 6, bytes, shot: false }) }
#[test]
fn extreme_image_metadata_does_not_overflow_or_keep_stale_images() {
    let mut stash = Stash::default();
    assert!(stash.push(image("old.png"), 1, picture(u64::MAX)).is_empty());
    assert_eq!(stash.push(image("new.png"), 2, picture(5)), vec!["old.png"]);
    assert_eq!(stash.items.len(), 1);
    assert_eq!(stash.items[0].kind, image("new.png"));
}
#[test]
fn extreme_pinned_image_does_not_count_against_unpinned_budget() {
    let mut stash = Stash::default();
    stash.push(image("pinned.png"), 1, picture(u64::MAX));
    stash.items[0].pinned = true;
    assert!(stash.push(image("new.png"), 2, picture(5)).is_empty());
    assert_eq!(stash.items.len(), 2);
}