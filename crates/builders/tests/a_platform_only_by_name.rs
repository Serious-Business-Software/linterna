//! A platform that only some games can run on is released when it is named, and is no reason for the others to fail.

use builders::{Artifact, Builder, Builders, GameInfo, Need, Release, Signing};
use std::path::Path;

/// A builder from outside the engine, known only through the trait.
struct Outside(&'static str);

impl Builder for Outside {
    fn platform(&self) -> &str {
        self.0
    }
    fn needs(&self, _: &GameInfo, _: &Release) -> Vec<Need> {
        vec![Need::new("a kit", "install the kit")]
    }
    fn prepare(&self, _: &GameInfo, _: &Release) -> anyhow::Result<()> {
        Ok(())
    }
    fn build(&self, _: &GameInfo, _: &Release, _: &Path) -> anyhow::Result<Vec<Artifact>> {
        Ok(vec![Artifact::new("game.rom", "rom", Signing::NotNeeded)])
    }
}

fn names(chosen: &[&dyn Builder]) -> Vec<String> {
    chosen.iter().map(|b| b.platform().to_string()).collect()
}

#[test]
fn it_is_left_out_unless_it_is_named() {
    let all = Builders::new()
        .with(Outside("web"))
        .with_by_name(Outside("handheld"))
        .with(Outside("ios"));
    assert_eq!(names(&all.choose(&[]).unwrap()), ["web", "ios"]);
    let one = all.choose(&["handheld".to_string()]).unwrap();
    assert_eq!(names(&one), ["handheld"]);
    let both = all.choose(&["handheld".into(), "web".into()]).unwrap();
    assert_eq!(names(&both), ["web", "handheld"]);
    let e = all.choose(&["wii".to_string()]).err().unwrap().to_string();
    assert!(e.contains("web, handheld, ios"), "{e}");
}

#[test]
fn with_nothing_else_it_has_to_be_named() {
    let all = Builders::new().with_by_name(Outside("handheld"));
    let e = all.choose(&[]).err().unwrap().to_string();
    assert_eq!(e, "name a platform with --platform; there are handheld");
    assert_eq!(all.choose(&["handheld".to_string()]).unwrap().len(), 1);
}
