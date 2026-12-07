use super::discover_commands;
use std::{
  fs,
  os::unix::fs::{symlink, PermissionsExt},
  path::Path,
};

fn command(path: &Path) {
  fs::write(path, "#!/bin/sh\nexit 1\n").unwrap();
  fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn inventory_respects_path_order_and_finds_developer_commands() {
  let root = std::env::temp_dir().join(format!("tendkit-inventory-{}", std::process::id()));
  let home = root.join("home");
  let system = root.join("system");
  let first = home.join("first");
  let second = home.join("second");
  let cargo = home.join(".cargo/bin");
  for dir in [&first, &second, &cargo, &system] {
    fs::create_dir_all(dir).unwrap();
  }
  command(&first.join("runtime"));
  command(&system.join("system-command"));
  command(&system.join("runtime"));
  symlink(system.join("system-command"), second.join("system-alias")).unwrap();
  command(&second.join("runtime"));
  command(&cargo.join("forge"));
  symlink(cargo.join("forge"), second.join("forge-alias")).unwrap();
  fs::write(first.join("readme"), "Documentation").unwrap();

  let mut entries = Vec::new();
  discover_commands(&home, vec![system, first.clone(), second.clone()], &mut entries);
  let mut paths: Vec<_> = entries.into_iter().map(|entry| entry.path).collect();
  paths.sort();
  let mut expected = [first.join("runtime"), second.join("forge-alias"), cargo.join("forge")];
  expected.sort();
  assert_eq!(paths, expected);
  fs::remove_dir_all(root).unwrap();
}
