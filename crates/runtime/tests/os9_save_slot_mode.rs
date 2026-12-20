use game::save::SaveStore;
use runtime::saves::SaveFolder;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT: AtomicU32 = AtomicU32::new(0);

fn scratch(name: &str) -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("os9-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn mode(path: &std::path::Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_new_slot_file_is_owner_only() {
    let dir = scratch("new");
    let mut folder = SaveFolder::new(dir.join("slots"));
    folder
        .write("linterna-cloud-auth", "{\"token\":\"x\"}")
        .unwrap();
    assert_eq!(mode(&dir.join("slots/linterna-cloud-auth.json")), 0o600);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_overwritten_slot_file_stays_owner_only() {
    let dir = scratch("over");
    let mut folder = SaveFolder::new(dir.join("slots"));
    folder.write("linterna-cloud-auth", "one").unwrap();
    std::fs::set_permissions(
        dir.join("slots/linterna-cloud-auth.json"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    folder.write("linterna-cloud-auth", "two").unwrap();
    assert_eq!(mode(&dir.join("slots/linterna-cloud-auth.json")), 0o600);
    let _ = std::fs::remove_dir_all(&dir);
}
