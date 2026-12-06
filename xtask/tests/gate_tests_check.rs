use xtask::gate::checks::tests::passed;

#[test]
fn passed_counts_sum_over_every_test_binary() {
    let out = "test result: ok. 4 passed; 0 failed\ntest result: FAILED. 9 passed; 1 failed\ntest result: ok. 3 passed; 0 failed\n";
    assert_eq!(passed(out), 7);
}
