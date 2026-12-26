---
title: "Set up the stores"
weight: 35
description: "What the owner of a game must make in App Store Connect and Play Console before purchases, leaderboards and achievements work, step by step, and what each step unlocks."
engine_version: "%%ENGINE_VERSION%%"
---

This page lists what the owner of a game must make in App Store Connect and Play Console, in order. The engine creates and changes nothing in either: `cargo xtask store <game>` and `cargo xtask social <game>` only print the products, achievements and boards to enter. Skip the parts a game does not use. The steps come from Apple's and Google's documentation in December 2026 and have not been walked through with a real game yet.

## Apple: once for each game

1. Join the Apple Developer Program, and in App Store Connect make an app record with the game's bundle id.
2. Put your team id in `Config/Local.xcconfig` of the generated project. Xcode then signs the app.

### Apple: to sell

1. In App Store Connect > Business, sign the Paid Apps agreement and fill in the bank and tax forms. Products do not load before that.
2. Keep the In-App Purchase capability on the app id.
3. Enter each product `cargo xtask store <game>` prints, with its id exactly as written, a price and a review screenshot.
4. To try purchases without money, make a sandbox tester under Users and Access. `Products.storekit` in Xcode needs none of this.
5. Submit the first products together with a version of the app.

### Apple: leaderboards and achievements

1. Tick Game Center on the app's version, and keep the Game Center capability on the app id. The generated project has the entitlement.
2. Enter each achievement `cargo xtask social <game>` prints, with points (at most 100 each and 1,000 in all) and a 1024 by 1024 image. An app can have 100 achievements.
3. Enter each board as a classic leaderboard with an integer score, the submission type Best Score and the printed sort order. An app can have 100 boards.
4. Add the achievements and boards to the app version before you submit it: the first ones are reviewed with it.
5. Test with a development build and a real Apple Account. Apple has no separate test servers, so test scores are real. Delete the test data in App Store Connect before release.

A Mac game has Game Center and the App Store only in its Mac App Store build, not in a direct download.

## Google: once for each game

1. Make a Play Console developer account, and an app with the game's `applicationId`, marked as a game.
2. Turn on Play App Signing and keep your upload key outside the repository.

### Google: to sell

1. Make a payments profile in Play Console.
2. Build with `services = ["store"]` and upload the bundle to a track. Internal testing is enough. Play Console takes no products before a build with the billing library is there.
3. Enter each product `cargo xtask store <game>` prints under Monetize with Play > Products, with its id exactly as written. A one-time product needs an active purchase option, and a subscription one active auto-renewing base plan. An id can never be changed or used again.
4. Add your testers under Settings > License testing. **A tester on a track who is not a license tester pays real money.**
5. Each tester opens the track's opt-in link once. New products can take a few hours to appear.

### Google: leaderboards and achievements

1. In Play Console, open Grow users > Play Games Services > Setup, and make a new game there. Link it to a Google Cloud project and turn on the Play Games Services API in that project.
2. Fill in the OAuth consent screen with the scopes `games` and `games_lite`, and publish it.
3. Make an Android credential for each certificate that signs the app: Play App Signing's, your upload key's and, for testing, your debug key's. Each needs an OAuth client with the package name and that certificate's SHA-1. A missing one makes sign-in fail with no clear message.
4. Copy the project number into `play_games.app_id` in the game's manifest, in quotes.
5. Enter each achievement `cargo xtask social <game>` prints, with a 512 by 512 icon and points in multiples of 5, at most 2,000 in all. Google wants at least 10 achievements. "Incremental" and the number of steps must match what is printed.
6. Enter each leaderboard with the printed order. The order cannot change once it is published.
7. Copy Google's id for each into the manifest, run `cargo xtask social <game>` again until nothing says `NOT SENT`, and write the Android project again.
8. Add testers in the Play Games Services setup, yourself included. Until it is published only they can sign in.
9. Publish the Play Games Services project at least two hours before the game.

### Google: the Data safety form

Google's libraries contact Google. Say in the Data safety form what the billing and Play Games libraries collect, as Google's own pages for them list it. A friend list may be kept 30 days at most and not used for advertising. The engine keeps none.
