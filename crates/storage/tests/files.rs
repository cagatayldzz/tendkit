use std::{
  fs,
  path::PathBuf,
  time::{Duration, UNIX_EPOCH},
};
use tendkit_storage::latest_cache::LatestVersionCache;

fn temp_path(name: &str) -> PathBuf {
  static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
  let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
  std::env::temp_dir().join(format!("tendkit-{name}-{}-{n}", std::process::id()))
}

#[test]
fn latest_version_cache_persists_across_instances_and_expires() {
  let path = temp_path("latest").with_extension("json");
  let key = LatestVersionCache::key("bun", Some("Bun"));
  let checked_at = UNIX_EPOCH + Duration::from_secs(1_000_000);
  let mut cache = LatestVersionCache::load(path.clone());
  cache.store("1.4.3", &key, checked_at);

  let reloaded = LatestVersionCache::load(path.clone());
  assert_eq!(reloaded.fresh(&key, checked_at + Duration::from_secs(60)).map(|e| e.version.as_str()), Some("1.4.3"));
  assert!(reloaded.fresh(&key, checked_at + LatestVersionCache::LIFETIME).is_none());
  assert_eq!(reloaded.entry(&key).map(|e| e.version.as_str()), Some("1.4.3"));
  assert!(reloaded.fresh(&LatestVersionCache::key("bun", Some("Homebrew")), checked_at).is_none());

  cache.remove_all();
  assert!(LatestVersionCache::load(path).entry(&key).is_none());
}

#[test]
fn latest_version_cache_ignores_unreadable_files() {
  let path = temp_path("latest-invalid").with_extension("json");
  fs::write(&path, "not json").unwrap();
  assert!(LatestVersionCache::load(path.clone()).entry("node|Homebrew").is_none());
  let _ = fs::remove_file(path);
}
