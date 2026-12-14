//! Read-only listing of what is installed globally through each tool. Only file
//! metadata and manifests are read; no command is launched.

use std::{
  env, fs,
  path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PackageKind {
  Formula,
  Cask,
  Package,
  Plugin,
  Skill,
  McpServer,
  Agent,
  Command,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
  pub kind: PackageKind,
  pub name: String,
  pub version: Option<String>,
}

/// The installation whose global packages are listed.
#[derive(Clone, Copy, Debug)]
pub struct Target<'a> {
  pub tool: &'a str,
  pub binary: &'a Path,
  pub version: Option<&'a str>,
  /// Owned by the operating system, so its own packages are not the user's.
  pub system: bool,
}

/// The per-user directories the tools keep their global packages in.
#[derive(Clone, Debug)]
pub struct Roots {
  pub home: PathBuf,
  pub bun: PathBuf,
  pub cargo: PathBuf,
  pub claude: PathBuf,
  pub claude_state: PathBuf,
  pub codex: PathBuf,
  pub npm_prefix: Option<PathBuf>,
}

impl Roots {
  pub fn from_home(home: &Path) -> Self {
    Self {
      home: home.to_path_buf(),
      bun: home.join(".bun"),
      cargo: home.join(".cargo"),
      claude: home.join(".claude"),
      claude_state: home.join(".claude.json"),
      codex: home.join(".codex"),
      npm_prefix: npmrc_prefix(home),
    }
  }

  /// The defaults, adjusted by the directory overrides each tool honors.
  pub fn from_env(home: &Path) -> Self {
    let directory = |name: &str| env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let mut roots = Self::from_home(home);
    if let Some(path) = directory("BUN_INSTALL") {
      roots.bun = path;
    }
    if let Some(path) = directory("CARGO_HOME") {
      roots.cargo = path;
    }
    if let Some(path) = directory("CLAUDE_CONFIG_DIR") {
      roots.claude_state = path.join(".claude.json");
      roots.claude = path;
    }
    if let Some(path) = directory("CODEX_HOME") {
      roots.codex = path;
    }
    if let Some(path) = directory("NPM_CONFIG_PREFIX") {
      roots.npm_prefix = Some(path);
    }
    roots
  }
}

pub fn discover(target: Target, roots: &Roots) -> Vec<Package> {
  let mut packages = match target.tool {
    "homebrew" => homebrew(target.binary),
    "node" => npm(target.binary, roots),
    "bun" => bun(roots),
    "python" => python(target, roots),
    "rust" => cargo(roots),
    "codex" => codex(roots),
    "claude" => claude(roots),
    _ => Vec::new(),
  };
  packages.sort_by_cached_key(|package| (package.kind, package.name.to_lowercase(), package.version.clone()));
  packages.dedup();
  packages
}

fn package(kind: PackageKind, name: impl Into<String>, version: Option<String>) -> Package {
  Package { kind, name: name.into(), version }
}

/// Visible entries of a directory, or nothing when it cannot be read.
fn entries(directory: &Path) -> Vec<(String, PathBuf)> {
  let Ok(read) = fs::read_dir(directory) else {
    return Vec::new();
  };
  read
    .flatten()
    .filter_map(|entry| {
      let name = entry.file_name().into_string().ok()?;
      (!name.starts_with('.')).then(|| (name, entry.path()))
    })
    .collect()
}

fn json(path: &Path) -> serde_json::Value {
  fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Formulae the user asked for (dependencies are left out) and every cask.
fn homebrew(binary: &Path) -> Vec<Package> {
  let Some(prefix) = binary.parent().and_then(Path::parent) else {
    return Vec::new();
  };
  let mut packages = Vec::new();
  for (name, directory) in entries(&prefix.join("Cellar")) {
    for (version, keg) in entries(&directory) {
      if json(&keg.join("INSTALL_RECEIPT.json"))["installed_on_request"].as_bool() != Some(false) {
        packages.push(package(PackageKind::Formula, name.clone(), Some(version)));
      }
    }
  }
  for (name, directory) in entries(&prefix.join("Caskroom")) {
    for (version, _) in entries(&directory) {
      packages.push(package(PackageKind::Cask, name.clone(), Some(version)));
    }
  }
  packages
}

/// The prefix that owns an executable. Homebrew keeps global packages in its own
/// prefix rather than in the versioned keg.
fn prefix_of(binary: &Path) -> Option<PathBuf> {
  let resolved = fs::canonicalize(binary).ok()?;
  if let Some(cellar) = resolved.ancestors().find(|path| path.file_name().is_some_and(|name| name == "Cellar")) {
    return cellar.parent().map(Path::to_path_buf);
  }
  resolved.parent().and_then(Path::parent).map(Path::to_path_buf)
}

fn npmrc_prefix(home: &Path) -> Option<PathBuf> {
  let content = fs::read_to_string(home.join(".npmrc")).ok()?;
  let value = content.lines().filter_map(|line| line.split_once('=')).find(|(key, _)| key.trim() == "prefix")?.1.trim();
  let value = value.trim_matches(['"', '\'']);
  match value.strip_prefix("~/").or_else(|| value.strip_prefix("${HOME}/")) {
    Some(rest) => Some(home.join(rest)),
    None => Some(PathBuf::from(value)),
  }
}

fn npm(node: &Path, roots: &Roots) -> Vec<Package> {
  let Some(prefix) = roots.npm_prefix.clone().or_else(|| prefix_of(node)) else {
    return Vec::new();
  };
  let modules = if cfg!(windows) { prefix.join("node_modules") } else { prefix.join("lib/node_modules") };
  let mut packages = Vec::new();
  for (name, path) in entries(&modules) {
    let scoped = if name.starts_with('@') {
      entries(&path).into_iter().map(|(child, path)| (format!("{name}/{child}"), path)).collect()
    } else {
      vec![(name, path)]
    };
    for (name, path) in scoped {
      // npm and Corepack come with Node.js.
      let manifest = json(&path.join("package.json"));
      if name != "npm" && name != "corepack" && manifest.is_object() {
        packages.push(package(PackageKind::Package, name, manifest["version"].as_str().map(String::from)));
      }
    }
  }
  packages
}

/// Bun's global directory also holds dependencies, so only its manifest names count.
fn bun(roots: &Roots) -> Vec<Package> {
  let global = roots.bun.join("install/global");
  let manifest = json(&global.join("package.json"));
  let Some(dependencies) = manifest["dependencies"].as_object() else {
    return Vec::new();
  };
  dependencies
    .keys()
    .map(|name| {
      let version = json(&global.join("node_modules").join(name).join("package.json"))["version"].as_str().map(String::from);
      package(PackageKind::Package, name.clone(), version)
    })
    .collect()
}

fn python(target: Target, roots: &Roots) -> Vec<Package> {
  let Some(release) = target.version.map(|version| version.split('.').take(2).collect::<Vec<_>>().join(".")) else {
    return Vec::new();
  };
  let user = if cfg!(target_os = "macos") {
    roots.home.join(format!("Library/Python/{release}/lib/python/site-packages"))
  } else {
    roots.home.join(format!(".local/lib/python{release}/site-packages"))
  };
  let mut directories = vec![user];
  if !target.system {
    directories.extend(prefix_of(target.binary).map(|prefix| prefix.join(format!("lib/python{release}/site-packages"))));
  }
  directories
    .iter()
    .flat_map(|directory| entries(directory))
    .filter_map(|(name, _)| {
      let stem = name.strip_suffix(".dist-info").or_else(|| name.strip_suffix(".egg-info"))?;
      let mut parts = stem.split('-');
      let name = parts.next()?.to_string();
      Some(package(PackageKind::Package, name, parts.next().map(String::from)))
    })
    .collect()
}

/// `cargo install` records each crate as `name version (source)`.
fn cargo(roots: &Roots) -> Vec<Package> {
  let record = json(&roots.cargo.join(".crates2.json"));
  let Some(installs) = record["installs"].as_object() else {
    return Vec::new();
  };
  installs
    .keys()
    .filter_map(|key| {
      let mut parts = key.split(' ');
      let name = parts.next()?;
      Some(package(PackageKind::Package, name, parts.next().map(String::from)))
    })
    .collect()
}

/// Skills are folders holding a `SKILL.md`, possibly grouped one or two levels deep.
fn skills(directory: &Path, depth: u8, packages: &mut Vec<Package>) {
  for (name, path) in entries(directory) {
    if path.join("SKILL.md").is_file() {
      packages.push(package(PackageKind::Skill, name, None));
    } else if depth > 0 && path.is_dir() {
      skills(&path, depth - 1, packages);
    }
  }
}

fn markdown_files(directory: &Path, kind: PackageKind, packages: &mut Vec<Package>) {
  packages.extend(entries(directory).into_iter().filter_map(|(name, _)| Some(package(kind, name.strip_suffix(".md")?, None))));
}

/// Only names are read from the configuration files, which may also hold secrets.
fn claude(roots: &Roots) -> Vec<Package> {
  let mut packages = Vec::new();
  if let Some(plugins) = json(&roots.claude.join("plugins/installed_plugins.json"))["plugins"].as_object() {
    for (id, installs) in plugins {
      // Project and local scopes belong to a single folder.
      let global = installs.as_array().into_iter().flatten().find(|install| matches!(install["scope"].as_str(), Some("user" | "managed")));
      if let Some(install) = global {
        let name = id.split('@').next().unwrap_or(id);
        let version = install["version"].as_str().filter(|version| *version != "unknown").map(String::from);
        packages.push(package(PackageKind::Plugin, name, version));
      }
    }
  }
  if let Some(servers) = json(&roots.claude_state)["mcpServers"].as_object() {
    packages.extend(servers.keys().map(|name| package(PackageKind::McpServer, name.clone(), None)));
  }
  skills(&roots.claude.join("skills"), 2, &mut packages);
  markdown_files(&roots.claude.join("agents"), PackageKind::Agent, &mut packages);
  markdown_files(&roots.claude.join("commands"), PackageKind::Command, &mut packages);
  packages
}

fn codex(roots: &Roots) -> Vec<Package> {
  let mut packages = Vec::new();
  let config = fs::read_to_string(roots.codex.join("config.toml")).ok().and_then(|content| content.parse::<toml::Table>().ok()).unwrap_or_default();
  if let Some(plugins) = config.get("plugins").and_then(toml::Value::as_table) {
    packages.extend(plugins.keys().map(|id| package(PackageKind::Plugin, id.split('@').next().unwrap_or(id), None)));
  }
  if let Some(servers) = config.get("mcp_servers").and_then(toml::Value::as_table) {
    packages.extend(servers.keys().map(|name| package(PackageKind::McpServer, name.clone(), None)));
  }
  skills(&roots.codex.join("skills"), 2, &mut packages);
  markdown_files(&roots.codex.join("prompts"), PackageKind::Command, &mut packages);
  packages
}

#[cfg(test)]
#[path = "../tests/packages.rs"]
mod tests;
