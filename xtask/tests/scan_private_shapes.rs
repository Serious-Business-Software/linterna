//! The shapes `scan-private` looks for in text (games split plan, section 7): each one is found, and ordinary text
//! that looks close (`task-`, `disk-cache`, `icon@2x.png`, `pos.local`, a bare `/Users/`, a placeholder team) is not.

use devtools::scan_private::shapes;

#[test]
fn the_shapes_are_narrow() {
    let rules =
        |line: &str| -> Vec<&'static str> { shapes(line).into_iter().map(|(r, _, _)| r).collect() };
    assert_eq!(rules("open /Users/someone/code/x"), ["home path"]);
    assert_eq!(rules("DEVELOPMENT_TEAM = ABCDE12345"), ["team id"]);
    assert!(rules("DEVELOPMENT_TEAM = YOUR_TEAM_ID").is_empty());
    assert!(rules("DEVELOPMENT_TEAM =").is_empty());
    assert_eq!(rules("mail a.person@example.com now"), ["email"]);
    assert_eq!(
        rules(&format!("{}{}", "AKIA", "ABCDEFGHIJKLMNOP")),
        ["AWS key"]
    );
    assert_eq!(
        rules(&format!("t={}{}", "ghp_", "a".repeat(36))),
        ["GitHub token"]
    );
    assert_eq!(rules(&format!("{}{}", "sk-", "x".repeat(24))), ["API key"]);
    assert_eq!(
        rules(&format!("{}{}", "xoxb-", "1".repeat(12))),
        ["Slack token"]
    );
    for clean in [
        "task-0123456789abcdefghijklmn",
        "disk-cache-0123456789abcdefghijkl",
        "icon@2x.png",
        "pos.local",
        "/Users/",
    ] {
        assert!(rules(clean).is_empty(), "{clean}");
    }
}
