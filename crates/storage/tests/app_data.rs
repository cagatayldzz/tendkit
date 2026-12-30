use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
  fn new() -> Self {
    let path = std::env::temp_dir().join(format!("tendkit-app-data-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    fs::create_dir_all(&path).unwrap();
    Self(fs::canonicalize(path).unwrap())
  }

  fn folder(&self, relative: &str) -> PathBuf {
    let path = support(&self.0).join(relative);
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("data"), b"data").unwrap();
    path
  }
}

impl Drop for Fixture {
  fn drop(&mut self) {
    fs::remove_dir_all(&self.0).unwrap();
  }
}

fn inventory() -> Inventory {
  let mut inventory = Inventory::default();
  for name in ["Visual Studio Code", "Code", "com.google.Chrome", "codex"] {
    inventory.add(name);
  }
  inventory
}

#[test]
fn only_folders_without_an_installed_owner_are_leftovers() {
  let fixture = Fixture::new();
  let removed = fixture.folder("UnityHub");
  for used in ["Code", "Google", "Codex", "com.apple.wallpaper", "MobileSync", "TendKit"] {
    fixture.folder(used);
  }
  let (candidates, skipped) = discover_with(&fixture.0, &inventory(), Duration::ZERO, 0, u64::MAX);
  assert_eq!(skipped, 0);
  assert_eq!(candidates.len(), 1);
  assert_eq!(candidates[0].path, removed);
  assert_eq!(candidates[0].kind, CleanupKind::AppLeftover);
  assert!(!candidates[0].kind.recommended());
  assert!(candidates[0].validate(&fixture.0).is_ok());
}

#[test]
fn recent_data_and_failed_app_detection_propose_no_leftovers() {
  let fixture = Fixture::new();
  fixture.folder("Removed App");
  assert!(discover_with(&fixture.0, &inventory(), IDLE, 0, u64::MAX).0.is_empty());
  let (candidates, skipped) = discover_with(&fixture.0, &Inventory::default(), Duration::ZERO, 0, u64::MAX);
  assert!(candidates.is_empty());
  assert_eq!(skipped, 1);
}

#[test]
fn only_known_cache_directories_of_installed_apps_are_proposed() {
  let fixture = Fixture::new();
  let cache = fixture.folder("Code/CachedData");
  fixture.folder("Code/User");
  fixture.folder("Code/update");
  let (candidates, _) = discover_with(&fixture.0, &inventory(), Duration::ZERO, 0, 0);
  assert_eq!(candidates.len(), 1);
  assert_eq!(candidates[0].path, cache);
  assert_eq!(candidates[0].kind, CleanupKind::AppCache);
  assert!(candidates[0].validate(&fixture.0).is_ok());
  assert!(is_cache_location(&support(&fixture.0).join("LarkInternational/update"), &fixture.0));
  assert!(!is_leftover_location(&support(&fixture.0).join("Code/User"), &fixture.0));
}
