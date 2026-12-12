//! QW-4c: the browser player's sound captions are off until the page turns them on with `set_captions`.

#[test]
fn captions_start_off_and_follow_the_page() {
    assert!(!web::captions_on());
    web::set_captions(true);
    assert!(web::captions_on());
    web::set_captions(false);
    assert!(!web::captions_on());
}
