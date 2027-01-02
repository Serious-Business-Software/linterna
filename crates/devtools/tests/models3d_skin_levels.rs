//! The simpler versions of a part that bends are as close to the full part as they say, also when it is bent.

mod support {
    pub mod tube;
}

use support::tube::{Weights, smooth, torn, versions};

#[test]
fn every_version_is_as_close_as_it_says_when_bent() {
    for (what, weights) in [("smooth", smooth as Weights), ("torn", torn)] {
        let turns = [0.0, 0.5, -0.9];
        for (turn, all) in turns.into_iter().zip(versions(weights, 64, turns)) {
            for (tris, said, off) in all {
                assert!(
                    off <= said,
                    "{what} at {turn}: {tris} triangles are {off} off and not {said}"
                );
            }
        }
    }
}
