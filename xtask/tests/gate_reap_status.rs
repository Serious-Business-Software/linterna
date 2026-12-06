use xtask::gate::env::status_alive;

const STATUS: &str =
    "Name:\tsh\nState:\tS (sleeping)\nUid:\t1000\t1000\t1000\t1000\nGid:\t1000\t1000\t1000\t1000\n";

#[test]
fn any_of_the_four_uids_counts() {
    assert!(status_alive(Some(STATUS), &[1000]));
    let saved = STATUS.replace("Uid:\t1000\t1000\t1000\t1000", "Uid:\t0\t0\t1001\t0");
    assert!(status_alive(Some(&saved), &[1001]));
    let root = STATUS.replace("Uid:\t1000\t1000\t1000\t1000", "Uid:\t0\t0\t0\t0");
    assert!(!status_alive(Some(&root), &[1000, 1001]));
}

#[test]
fn an_unreadable_or_malformed_status_counts_as_alive() {
    assert!(status_alive(None, &[1000]));
    let malformed = STATUS.replace("Uid:\t1000\t1000\t1000\t1000", "Uid:\tx");
    assert!(status_alive(Some(&malformed), &[1000]));
    let short = STATUS.replace("Uid:\t1000\t1000\t1000\t1000", "Uid:\t0\t0");
    assert!(status_alive(Some(&short), &[1000]));
    let missing = STATUS.replace("Uid:\t1000\t1000\t1000\t1000\n", "");
    assert!(status_alive(Some(&missing), &[1000]));
}
