//! Builders are plug-ins: a game's tool registers any mix of them by value, picks some by name, and hears about a
//! name that is unknown, malformed or taken twice before anything is built.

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
fn an_outside_builder_is_chosen_with_the_rest_in_registration_order() {
    let all = Builders::new()
        .with(Outside("web"))
        .with(Outside("handheld-2"));
    assert_eq!(names(&all.choose(&[]).unwrap()), ["web", "handheld-2"]);
    let one = all.choose(&["handheld-2".to_string()]).unwrap();
    assert_eq!(names(&one), ["handheld-2"]);
    let swapped = all.choose(&["handheld-2".into(), "web".into()]).unwrap();
    assert_eq!(names(&swapped), ["web", "handheld-2"], "always one order");
}

#[test]
fn an_unknown_platform_is_an_error_naming_the_choices() {
    let all = Builders::new().with(Outside("web")).with(Outside("ios"));
    let e = all.choose(&["wii".to_string()]).err().unwrap().to_string();
    assert!(e.contains("\"wii\"") && e.contains("web, ios"), "{e}");
}

#[test]
fn a_name_registered_twice_is_an_error_even_when_the_other_platform_is_chosen() {
    let all = Builders::new()
        .with(Outside("web"))
        .with(Outside("ios"))
        .with(Outside("ios"));
    let e = all.choose(&["web".to_string()]).err().unwrap().to_string();
    assert!(e.contains("two builders are called \"ios\""), "{e}");
}

#[test]
fn a_platform_name_is_lowercase_letters_digits_and_hyphens() {
    for bad in ["", "Web", "../web", "2ds", "my web"] {
        let all = Builders::new().with(Outside(bad));
        assert!(all.choose(&[]).is_err(), "{bad:?} was accepted");
    }
}

#[test]
fn no_builders_at_all_is_an_error() {
    assert!(Builders::new().choose(&[]).is_err());
}
