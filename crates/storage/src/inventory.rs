//! Read-only inventory of locally installed commands and macOS application bundles.

use std::{
  collections::HashSet,
  fs,
  path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InventoryKind {
  Command,
  Application,
}

pub struct InventoryEntry {
  pub name: String,
  pub path: PathBuf,
  pub kind: InventoryKind,
}

pub fn discover(home: &Path, path_dirs: Vec<PathBuf>) -> Vec<InventoryEntry> {
  let mut entries = Vec::new();
  discover_commands(home, path_dirs, &mut entries);

  if cfg!(target_os = "macos") {
    let applications = Path::new("/Applications");
    discover_applications(applications, &mut entries);
    discover_applications(&applications.join("Utilities"), &mut entries);
    if home.is_absolute() {
      discover_applications(&home.join("Applications"), &mut entries);
    }
  }

  entries.sort_by_cached_key(|entry| (entry.name.to_lowercase(), entry.path.clone()));
  entries
}

fn discover_applications(directory: &Path, entries: &mut Vec<InventoryEntry>) {
  for item in fs::read_dir(directory).into_iter().flatten().flatten() {
    let path = item.path();
    if item.file_type().is_ok_and(|kind| kind.is_dir())
      && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
      && path.join("Contents/Info.plist").is_file()
    {
      if let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) {
        entries.push(InventoryEntry { name: name.into(), path, kind: InventoryKind::Application });
      }
    }
  }
}

fn locally_installed(path: &Path, home: Option<&Path>) -> bool {
  home.is_some_and(|home| path.starts_with(home)) || ["/opt/homebrew", "/usr/local", "/opt/local"].iter().any(|prefix| path.starts_with(prefix))
}

fn discover_commands(home: &Path, path_dirs: Vec<PathBuf>, entries: &mut Vec<InventoryEntry>) {
  let canonical_home = home.canonicalize().ok().filter(|_| home.is_absolute() && home.parent().is_some());
  let mut visited = HashSet::new();
  let mut commands = HashSet::new();
  let local_bins = [".local/bin", ".cargo/bin", ".bun/bin", ".foundry/bin", "go/bin"];
  let extra_bins = local_bins.into_iter().filter(|_| home.is_absolute()).map(|dir| home.join(dir));
  for directory in path_dirs.into_iter().chain(extra_bins).filter(|dir| dir.is_absolute()) {
    let Ok(identity) = directory.canonicalize() else { continue };
    if !locally_installed(&identity, canonical_home.as_deref()) || !visited.insert(identity) {
      continue;
    }
    for item in fs::read_dir(directory).into_iter().flatten().flatten() {
      let path = item.path();
      let Some(name) = item.file_name().into_string().ok() else { continue };
      if !commands.contains(&name)
        && executable(&path)
        && path.canonicalize().is_ok_and(|target| locally_installed(&target, canonical_home.as_deref()))
      {
        commands.insert(name.clone());
        entries.push(InventoryEntry { name, path, kind: InventoryKind::Command });
      }
    }
  }
}

#[cfg(all(test, unix))]
#[path = "../tests/inventory.rs"]
mod tests;

#[cfg(unix)]
fn executable(path: &Path) -> bool {
  use std::os::unix::fs::PermissionsExt;

  fs::metadata(path).is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executable(path: &Path) -> bool {
  path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ["exe", "com", "cmd", "bat"].iter().any(|kind| ext.eq_ignore_ascii_case(kind)))
    && path.is_file()
}
