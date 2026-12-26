//! `status` tells the page that the player is typing into a text field (HG-5), for a page that has keys or panels of
//! its own.

#[test]
fn status_tells_the_page_about_the_edit() {
    let base = web::status_json_with_sleep(1, "0", None, None, false);
    for editing in [false, true] {
        let json = web::status_with_editing(&base, editing);
        let status: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(status["editing"], editing);
        assert_eq!(status["sleeping"], false);
    }
}
