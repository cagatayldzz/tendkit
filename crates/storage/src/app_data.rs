//! Application data under `~/Library/Application Support`: folders left behind by
//! removed apps and caches that apps rebuild. This module never deletes files.

use crate::cleanup::{measured, CleanupCandidate, CleanupKind};
use std::{
  collections::HashSet,
  fs,
  path::{Path, PathBuf},
  process::Command,
  time::{Duration, SystemTime},
};

/// Cache directory names shared by Electron and Chromium applications.
const CACHE_NAMES: [&str; 4] = ["Cache", "CachedData", "Code Cache", "GPUCache"];

/// Application-specific downloads that are safe to fetch again.
const KNOWN_CACHES: [&str; 2] = ["Claude/vm_bundles", "LarkInternational/update"];

/// System data that lives beside application folders without an app of its own.
const SYSTEM_FOLDERS: [&str; 14] = [
  "addressbook",
  "animoji",
  "callhistorydb",
  "callhistorytransactions",
  "clouddocs",
  "crashreporter",
  "diskimages",
  "dock",
  "fileprovider",
  "icloud",
  "knowledge",
  "mobilesync",
  "syncservices",
  "tendkit",
];

/// Bundle identifier parts that say nothing about the application.
const GENERIC_PARTS: [&str; 12] = ["com", "org", "net", "app", "apps", "dev", "desktop", "mac", "macos", "osx", "client", "helper"];

/// Data touched this recently is treated as in use.
const IDLE: Duration = Duration::from_secs(30 * 24 * 60 * 60);

const MIN_LEFTOVER_BYTES: u64 = 10 * 1024 * 1024;

const MIN_CACHE_BYTES: u64 = 50 * 1024 * 1024;

/// Names under which installed applications and commands may store data.
#[derive(Default)]
pub struct Inventory(HashSet<String>);

impl Inventory {
  pub fn add(&mut self, name: &str) {
    let full = normalize(name);
    if !full.is_empty() {
      self.0.insert(full);
    }
    if name.contains('.') {
      self.0.extend(name.split('.').map(normalize).filter(|part| part.len() > 2 && !GENERIC_PARTS.contains(&part.as_str())));
    }
  }

  /// Deliberately generous: a false match only hides a folder from review.
  fn uses(&self, folder: &str) -> bool {
    let mut names = Inventory::default();
    names.add(folder);
    names
      .0
      .iter()
      .any(|name| self.0.iter().any(|known| known == name || name.len() >= 4 && known.len() >= 4 && (known.contains(name) || name.contains(known))))
  }

  /// Read installed application bundles and commands. An empty result means
  /// detection failed, and no folder may then be called a leftover.
  fn installed(home: &Path) -> Self {
    let mut inventory = Self::default();
    for app in application_bundles(home) {
      if let Some(name) = app.file_stem() {
        inventory.add(&name.to_string_lossy());
      }
      let info = app.join("Contents/Info.plist");
      for key in ["CFBundleIdentifier", "CFBundleName", "CFBundleDisplayName"] {
        let output = Command::new("/usr/bin/plutil").args(["-extract", key, "raw", "-o", "-"]).arg(&info).output();
        if let Ok(output) = output {
          if output.status.success() {
            inventory.add(String::from_utf8_lossy(&output.stdout).trim());
          }
        }
      }
    }
    if inventory.0.is_empty() {
      return inventory;
    }
    let mut directories: Vec<PathBuf> = std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default();
    directories.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    directories.extend([".local/bin", ".bun/bin", ".cargo/bin"].map(|path| home.join(path)));
    for directory in directories {
      for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
        inventory.add(&entry.file_name().to_string_lossy());
      }
    }
    inventory
  }
}

fn application_bundles(home: &Path) -> Vec<PathBuf> {
  let mut bundles = Vec::new();
  let mut pending: Vec<(PathBuf, usize)> = ["/Applications", "/System/Applications"].map(|path| (PathBuf::from(path), 0)).into();
  pending.push((home.join("Applications"), 0));
  while let Some((directory, depth)) = pending.pop() {
    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
      let path = entry.path();
      if path.extension().is_some_and(|extension| extension == "app") {
        bundles.push(path);
      } else if depth < 2 && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
        pending.push((path, depth + 1));
      }
    }
  }
  // Spotlight finds applications installed elsewhere. Copies inside Library or
  // the Trash are downloads and helpers, not installed applications.
  if let Ok(output) = Command::new("/usr/bin/mdfind").arg("kMDItemContentType == 'com.apple.application-bundle'").output() {
    bundles.extend(
      String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(PathBuf::from)
        .filter(|path| !path.starts_with(home.join("Library")) && !path.starts_with(home.join(".Trash"))),
    );
  }
  bundles
}

fn normalize(name: &str) -> String {
  name.chars().filter(|character| character.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn support(home: &Path) -> PathBuf {
  home.join("Library/Application Support")
}

fn system_folder(name: &str) -> bool {
  name.starts_with('.')
    || name.to_lowercase().starts_with("com.apple")
    || name.starts_with("Apple")
    || SYSTEM_FOLDERS.contains(&normalize(name).as_str())
}

pub(crate) fn is_leftover_location(path: &Path, home: &Path) -> bool {
  path.parent() == Some(support(home).as_path()) && path.file_name().is_some_and(|name| !system_folder(&name.to_string_lossy()))
}

pub(crate) fn is_cache_location(path: &Path, home: &Path) -> bool {
  let Ok(relative) = path.strip_prefix(support(home)) else { return false };
  let parts: Vec<_> = relative.iter().map(|part| part.to_string_lossy()).collect();
  parts.len() == 2
    && !system_folder(&parts[0])
    && (CACHE_NAMES.contains(&parts[1].as_ref()) || KNOWN_CACHES.iter().any(|known| relative == Path::new(known)))
}

/// Whether the folder or anything directly inside it changed within `idle`.
fn recently_used(path: &Path, idle: Duration) -> bool {
  let now = SystemTime::now();
  std::iter::once(path.to_path_buf()).chain(fs::read_dir(path).into_iter().flatten().flatten().map(|entry| entry.path())).any(|path| {
    fs::symlink_metadata(path)
      .and_then(|metadata| metadata.modified())
      .map_or(true, |modified| now.duration_since(modified).unwrap_or_default() < idle)
  })
}

/// Propose leftovers of removed apps and large caches, with the number of
/// locations that could not be checked. macOS only.
pub fn discover(home: &Path) -> (Vec<CleanupCandidate>, usize) {
  if !cfg!(target_os = "macos") {
    return (Vec::new(), 0);
  }
  let Ok(home) = fs::canonicalize(home) else { return (Vec::new(), 1) };
  discover_with(&home, &Inventory::installed(&home), IDLE, MIN_LEFTOVER_BYTES, MIN_CACHE_BYTES)
}

fn discover_with(home: &Path, inventory: &Inventory, idle: Duration, min_leftover: u64, min_cache: u64) -> (Vec<CleanupCandidate>, usize) {
  let mut candidates = Vec::new();
  let mut skipped = usize::from(inventory.0.is_empty());
  let Ok(folders) = fs::read_dir(support(home)) else { return (candidates, 1) };
  for folder in folders.flatten() {
    let path = folder.path();
    if !folder.file_type().is_ok_and(|kind| kind.is_dir()) || !is_leftover_location(&path, home) {
      continue;
    }
    if !inventory.0.is_empty() && !inventory.uses(&folder.file_name().to_string_lossy()) && !recently_used(&path, idle) {
      match measured(CleanupCandidate::new(path.clone(), 0, CleanupKind::AppLeftover), home) {
        Some(candidate) if candidate.bytes >= min_leftover => {
          candidates.push(candidate);
          continue;
        }
        Some(_) => {}
        None => skipped += 1,
      }
    }
    for child in fs::read_dir(&path).into_iter().flatten().flatten() {
      let cache = child.path();
      if !child.file_type().is_ok_and(|kind| kind.is_dir()) || !is_cache_location(&cache, home) {
        continue;
      }
      match measured(CleanupCandidate::new(cache, 0, CleanupKind::AppCache), home) {
        Some(candidate) if candidate.bytes >= min_cache => candidates.push(candidate),
        Some(_) => {}
        None => skipped += 1,
      }
    }
  }
  candidates.sort_by(|left, right| right.bytes.cmp(&left.bytes).then_with(|| left.path.cmp(&right.path)));
  (candidates, skipped)
}

#[cfg(test)]
#[path = "../tests/app_data.rs"]
mod tests;
