//! What of a model's cloth can only be said of all its sheets together: caps, and what hangs on what (CLO-2 to CLO-4).

use crate::animation::SkinBindAsset3d;
use crate::cloth_rules::{ClothSheetRule3d, MOST_POINTS, MOST_SHEETS};
use std::collections::BTreeSet;

/// What `skel3d::ClothRig3d::new` refuses too, as the joint and the problem.
pub(crate) fn check_sheets(
    skin: &SkinBindAsset3d,
    sheets: &[ClothSheetRule3d],
) -> Result<(), (u16, &'static str)> {
    let up = |&joint: &u16| skin.joints[usize::from(joint)].parent;
    let top = |sheet: &ClothSheetRule3d| sheet.rows[0].first;
    if let Some(more) = sheets.get(MOST_SHEETS) {
        return Err((top(more), "a model has at most 128 sheets"));
    }
    // The sheet of each joint.
    let mut owner = vec![None; skin.joints.len()];
    let mut points = 0;
    for (i, sheet) in sheets.iter().enumerate() {
        if sheet.closed && sheet.rows.len() < 3 {
            return Err((top(sheet), "a closed sheet has three rows or more"));
        }
        for row in &sheet.rows {
            // A pin, and the end of each joint.
            points += 1;
            for joint in std::iter::successors(Some(row.last), up) {
                owner[usize::from(joint)] = Some(i);
                points += 1;
                if joint == row.first {
                    break;
                }
            }
            if points > MOST_POINTS {
                let problem = "all rows of a model together have at most 1024 points";
                return Err((row.first, problem));
            }
        }
    }
    let mut above = vec![BTreeSet::new(); sheets.len()];
    for (i, sheet) in sheets.iter().enumerate() {
        for row in &sheet.rows {
            for joint in std::iter::successors(up(&row.first), up) {
                match owner[usize::from(joint)] {
                    Some(own) if own == i => {
                        return Err((row.first, "a row hangs on its own sheet"));
                    }
                    Some(other) => _ = above[i].insert(other),
                    None => {}
                }
            }
        }
    }
    // Takes away what hangs on nothing that is left, until nothing is left or all that is hangs in a circle.
    let mut left: Vec<usize> = (0..sheets.len()).collect();
    while !left.is_empty() {
        let hangs = |i: &usize| above[*i].iter().any(|over| left.contains(over));
        let rest: Vec<usize> = left.iter().copied().filter(hangs).collect();
        if rest.len() == left.len() {
            let problem = "the sheet hangs on itself by way of others";
            return Err((top(&sheets[rest[0]]), problem));
        }
        left = rest;
    }
    Ok(())
}
