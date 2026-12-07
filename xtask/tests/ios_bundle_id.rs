//! iOS apps are registered under the owner's team as `dev.seriousbusiness.<Name>` (F-150), with the display name's
//! words run together in their own case: Wickwood is `dev.seriousbusiness.Wickwood`.

use xtask::ios::ios_bundle_identifier;

#[test]
fn ios_bundle_ids_are_the_owners_with_the_games_name() {
    assert_eq!(
        ios_bundle_identifier("wickwood"),
        "dev.seriousbusiness.Wickwood"
    );
    assert_eq!(
        ios_bundle_identifier("coin_rush"),
        "dev.seriousbusiness.CoinRush"
    );
    assert_eq!(ios_bundle_identifier("pong-2"), "dev.seriousbusiness.Pong2");
}
