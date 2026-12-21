//! One release runs every chosen builder at one version and is all or nothing: what is missing is reported for every
//! platform before anything is touched, and the output folder appears only when all of them built.

use anyhow::bail;
use builders::{Artifact, Builder, Builders, Bump, GameInfo, Need, Release, ReleaseArgs, Signing};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

type Log = Rc<RefCell<Vec<String>>>;

/// A platform that writes one file, or lacks something, or fails, and logs what it was asked.
struct Fake {
    name: &'static str,
    log: Log,
    lacks: Option<&'static str>,
    fails: bool,
    signing: Signing,
}

impl Fake {
    fn new(name: &'static str, log: &Log) -> Fake {
        Fake {
            name,
            log: log.clone(),
            lacks: None,
            fails: false,
            signing: Signing::Signed,
        }
    }
    fn note(&self, what: &str, release: &Release) {
        let line = format!("{what} {} {}+{}", self.name, release.version, release.build);
        self.log.borrow_mut().push(line);
    }
}

impl Builder for Fake {
    fn platform(&self) -> &str {
        self.name
    }
    fn needs(&self, _: &GameInfo, release: &Release) -> Vec<Need> {
        self.note("needs", release);
        let need = |what: &str| Need::new(what, format!("get {what}"));
        self.lacks.map(need).into_iter().collect()
    }
    fn prepare(&self, _: &GameInfo, release: &Release) -> anyhow::Result<()> {
        self.note("prepare", release);
        Ok(())
    }
    fn build(&self, _: &GameInfo, r: &Release, out: &Path) -> anyhow::Result<Vec<Artifact>> {
        self.note("build", r);
        std::fs::write(out.join("game.bin"), self.name)?;
        if self.fails {
            bail!("the compiler gave up");
        }
        Ok(vec![Artifact::new("game.bin", "binary", self.signing)])
    }
}

fn repo() -> PathBuf {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("builders-driver-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/lib.rs"), "").unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"coin_rush\"\nversion = \"1.2.0\"\nedition = \"2024\"\n\n[workspace]\n",
    )
    .unwrap();
    dir
}

fn args() -> ReleaseArgs {
    ReleaseArgs {
        game: "coin_rush".into(),
        platform: Vec::new(),
        bump: None,
        unsigned: false,
        check: false,
    }
}

fn releases(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root.join("dist/release/CoinRush")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn every_platform_builds_at_the_bumped_version_into_one_folder_with_a_record() {
    let (root, log) = (repo(), Log::default());
    let mut web = Fake::new("web", &log);
    web.signing = Signing::NotNeeded;
    let all = Builders::new().with(web).with(Fake::new("ios", &log));
    let bump = Some(Bump::Minor);
    let out = all.release(&root, &ReleaseArgs { bump, ..args() });
    let out = out.unwrap().unwrap();
    assert_eq!(out, root.join("dist/release/CoinRush/1.3.0-2"));
    assert_eq!(releases(&root), ["1.3.0-2"], "no staging folder is left");
    assert_eq!(
        *log.borrow(),
        [
            "needs web 1.3.0+2",
            "needs ios 1.3.0+2",
            "prepare web 1.3.0+2",
            "prepare ios 1.3.0+2",
            "build web 1.3.0+2",
            "build ios 1.3.0+2",
        ]
    );
    assert_eq!(
        std::fs::read_to_string(out.join("ios/game.bin")).unwrap(),
        "ios"
    );
    let record = std::fs::read_to_string(out.join("release.json")).unwrap();
    let record: serde_json::Value = serde_json::from_str(&record).unwrap();
    assert_eq!(record["game"], "coin_rush");
    assert_eq!(record["version"], "1.3.0");
    assert_eq!(record["build"], 2);
    assert!(record["commit"].is_null(), "not a git repository");
    assert_eq!(
        record["artifacts"],
        serde_json::json!([
            {"platform": "web", "path": "web/game.bin", "kind": "binary", "signing": "not needed"},
            {"platform": "ios", "path": "ios/game.bin", "kind": "binary", "signing": "signed"},
        ])
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn everything_missing_is_reported_at_once_and_nothing_is_touched() {
    let (root, log) = (repo(), Log::default());
    let before = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let (mut ios, mut android) = (Fake::new("ios", &log), Fake::new("android", &log));
    ios.lacks = Some("a Mac");
    android.lacks = Some("the Android SDK");
    let all = Builders::new()
        .with(Fake::new("web", &log))
        .with(ios)
        .with(android);
    let bump = Some(Bump::Patch);
    let e = all.release(&root, &ReleaseArgs { bump, ..args() });
    let e = e.unwrap_err().to_string();
    assert!(e.contains("ios: a Mac") && e.contains("get a Mac"), "{e}");
    assert!(e.contains("android: the Android SDK"), "{e}");
    assert!(log.borrow().iter().all(|l| l.starts_with("needs")));
    let after = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert_eq!(after, before, "the version was not moved");
    assert!(!root.join("dist").exists());

    let web = vec!["web".to_string()];
    let narrowed = ReleaseArgs {
        platform: web,
        ..args()
    };
    assert!(all.release(&root, &narrowed).unwrap().is_some());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn one_failed_platform_leaves_no_release_and_says_which() {
    let (root, log) = (repo(), Log::default());
    let mut ios = Fake::new("ios", &log);
    ios.fails = true;
    let all = Builders::new().with(Fake::new("web", &log)).with(ios);
    let bump = Some(Bump::Major);
    let e = all.release(&root, &ReleaseArgs { bump, ..args() });
    let e = format!("{:#}", e.unwrap_err());
    assert!(
        e.contains("ios") && e.contains("the compiler gave up"),
        "{e}"
    );
    assert!(
        e.contains("already at 2.0.0"),
        "says not to bump twice: {e}"
    );
    assert!(releases(&root).is_empty(), "{:?}", releases(&root));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_signed_release_takes_no_unsigned_file_and_is_never_replaced() {
    let (root, log) = (repo(), Log::default());
    let mut mac = Fake::new("mac", &log);
    mac.signing = Signing::Unsigned;
    let all = Builders::new().with(mac);
    let e = all.release(&root, &args()).unwrap_err().to_string();
    assert!(e.contains("mac") && e.contains("--unsigned"), "{e}");
    let unsigned = ReleaseArgs {
        unsigned: true,
        ..args()
    };
    for _ in 0..2 {
        all.release(&root, &unsigned).unwrap();
    }
    assert_eq!(releases(&root), ["1.2.0-1-unsigned"]);

    let signed = Builders::new().with(Fake::new("mac", &log));
    signed.release(&root, &args()).unwrap();
    let e = signed.release(&root, &args()).unwrap_err().to_string();
    assert!(e.contains("1.2.0-1") && e.contains("--bump build"), "{e}");
    let _ = std::fs::remove_dir_all(&root);
}

/// A builder that claims a file it never made, or one outside its folder.
struct Liar(&'static str);

impl Builder for Liar {
    fn platform(&self) -> &str {
        "liar"
    }
    fn needs(&self, _: &GameInfo, _: &Release) -> Vec<Need> {
        Vec::new()
    }
    fn prepare(&self, _: &GameInfo, _: &Release) -> anyhow::Result<()> {
        Ok(())
    }
    fn build(&self, _: &GameInfo, _: &Release, _: &Path) -> anyhow::Result<Vec<Artifact>> {
        let made = Artifact::new(self.0, "binary", Signing::Signed);
        Ok(if self.0.is_empty() {
            vec![]
        } else {
            vec![made]
        })
    }
}

#[test]
fn a_builder_must_have_made_what_it_reports() {
    let root = repo();
    for claim in ["", "missing.bin", "../../../../Cargo.toml"] {
        let all = Builders::new().with(Liar(claim));
        assert!(all.release(&root, &args()).is_err(), "{claim:?} passed");
    }
    assert!(releases(&root).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_check_only_asks_what_is_missing() {
    let (root, log) = (repo(), Log::default());
    let all = Builders::new().with(Fake::new("web", &log));
    let check = ReleaseArgs {
        check: true,
        ..args()
    };
    assert!(all.release(&root, &check).unwrap().is_none());
    assert_eq!(*log.borrow(), ["needs web 1.2.0+1"]);
    assert!(!root.join("dist").exists());
    let _ = std::fs::remove_dir_all(&root);
}
