use super::{brew_recipe, env, fs, home, primary, snapshot, tool, InstallPlan, InstallStep, Installation, Path, Recipe, Snapshot, StepAction};

fn native_entry(installed: &Installation, expected: &Path, payload_dir: &Path) -> bool {
  let path = Path::new(&installed.path);
  if path != expected {
    return false;
  }
  let Ok(metadata) = fs::symlink_metadata(path) else { return false };
  metadata.is_file() || (metadata.is_symlink() && fs::canonicalize(path).is_ok_and(|real| real.starts_with(payload_dir)))
}

fn npm_recipe(id: &str, path: &Path, state: &Snapshot) -> Option<Recipe> {
  let package = match id {
    "codex" => "@openai/codex",
    "claude" => "@anthropic-ai/claude-code",
    "opencommit" => "opencommit",
    _ => return None,
  };
  primary(state, "npm")?.version.as_ref()?;
  let bin = path.parent()?;
  let root = bin.parent()?.join("lib/node_modules").join(package);
  if bin.file_name()? != "bin" || !fs::canonicalize(path).ok()?.starts_with(fs::canonicalize(root).ok()?) {
    return None;
  }
  Some(Recipe::NpmGlobal { package: package.into() })
}

fn bun_opencommit_recipe(path: &Path, state: &Snapshot) -> Option<Recipe> {
  primary(state, "bun")?.version.as_ref()?;
  let root = home().ok()?.join(".bun");
  let package = root.join("install/global/node_modules/opencommit");
  if path.parent()? != root.join("bin") || !fs::canonicalize(path).ok()?.starts_with(fs::canonicalize(package).ok()?) {
    return None;
  }
  Some(Recipe::Opencommit { manager: "bun".into() })
}

fn default_rustup_installation(path: &Path, home: &Path, canonical_home: &Path) -> bool {
  let cargo = home.join(".cargo");
  let rustup = home.join(".rustup");
  let default_homes =
    [("CARGO_HOME", &cargo), ("RUSTUP_HOME", &rustup)].into_iter().all(|(key, path)| env::var_os(key).is_none_or(|value| value == path.as_os_str()));
  // The official uninstaller clears data inside both directories. Keep it scoped to real, default user directories.
  default_homes
    && path == cargo.join("bin/rustc")
    && [".cargo", ".cargo/bin", ".rustup"]
      .into_iter()
      .all(|dir| fs::canonicalize(home.join(dir)).is_ok_and(|actual| actual == canonical_home.join(dir)))
    && fs::symlink_metadata(cargo.join("bin/rustup")).is_ok_and(|metadata| metadata.is_file())
}

fn removal_recipe(id: &str, installed: &Installation, state: &Snapshot) -> Option<Recipe> {
  installed.version.as_ref()?;
  if matches!(id, "homebrew" | "npm") {
    return None;
  }
  if installed.source == "Homebrew" {
    primary(state, "homebrew")?.version.as_ref()?;
    return brew_recipe(id, installed).ok();
  }
  let path = Path::new(&installed.path);
  if let Some(recipe) = npm_recipe(id, path, state) {
    return Some(recipe);
  }
  if id == "opencommit" && installed.source == "Bun" {
    return bun_opencommit_recipe(path, state);
  }
  let home = home().ok()?;
  let payload_home = fs::canonicalize(&home).ok()?;
  match (id, installed.source.as_str()) {
    ("rust", "rustup") if default_rustup_installation(path, &home, &payload_home) => Some(Recipe::Rustup),
    ("bun", "Bun") if native_entry(installed, &home.join(".bun/bin/bun"), &payload_home.join(".bun/bin")) => Some(Recipe::Bun),
    ("codex", "Native" | "Unknown") if native_entry(installed, &home.join(".local/bin/codex"), &payload_home.join(".codex/packages/standalone")) => {
      Some(Recipe::Codex)
    }
    ("claude", "Native") if native_entry(installed, &home.join(".local/bin/claude"), &payload_home.join(".local/share/claude/versions")) => {
      Some(Recipe::Claude { channel: String::new() })
    }
    _ => None,
  }
}

pub(super) fn removable(id: &str, state: &Snapshot) -> bool {
  cfg!(target_os = "macos") && primary(state, id).is_some_and(|installed| removal_recipe(id, installed, state).is_some())
}

pub fn build_removal_plan(selected: &[String], state: &Snapshot) -> Result<InstallPlan, String> {
  let [id] = selected else { return Err("Select exactly one tool to remove.".into()) };
  let entry = tool(id).ok_or("Unknown tool")?;
  let before = primary(state, id).ok_or("This installation cannot be removed by TendKit.")?;
  let recipe = removal_recipe(id, before, state).ok_or("This installation cannot be removed by TendKit.")?;
  Ok(InstallPlan {
    selected: selected.to_vec(),
    configure_shell: false,
    steps: vec![InstallStep {
      id: id.clone(),
      title: entry.title.into(),
      action: StepAction::Remove,
      target: String::new(),
      recipe,
      before: Some(before.clone()),
      dependencies: Vec::new(),
    }],
    package: None,
    shell_files: Vec::new(),
    shell_paths: Vec::new(),
  })
}

pub fn prepare_removal(selected: &[String]) -> Result<InstallPlan, String> {
  if !cfg!(target_os = "macos") {
    return Err("This installation cannot be removed by TendKit.".into());
  }
  build_removal_plan(selected, &snapshot())
}
