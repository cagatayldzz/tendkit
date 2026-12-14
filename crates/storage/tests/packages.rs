use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
  fn new() -> Self {
    let path = env::temp_dir().join(format!("tendkit-packages-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    fs::create_dir_all(&path).unwrap();
    Self(path)
  }

  fn write(&self, path: &str, content: &str) -> PathBuf {
    let path = self.0.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    path
  }

  fn list(&self, tool: &str, binary: &Path, version: Option<&str>) -> Vec<(PackageKind, String, Option<String>)> {
    let target = Target { tool, binary, version, system: false };
    discover(target, &Roots::from_home(&self.0)).into_iter().map(|package| (package.kind, package.name, package.version)).collect()
  }
}

impl Drop for Fixture {
  fn drop(&mut self) {
    fs::remove_dir_all(&self.0).unwrap();
  }
}

fn entry(kind: PackageKind, name: &str, version: Option<&str>) -> (PackageKind, String, Option<String>) {
  (kind, name.into(), version.map(String::from))
}

#[test]
fn homebrew_lists_requested_formulae_and_casks() {
  let fixture = Fixture::new();
  fixture.write("brew/Cellar/wget/1.25/INSTALL_RECEIPT.json", r#"{"installed_on_request":true}"#);
  fixture.write("brew/Cellar/openssl/3.5/INSTALL_RECEIPT.json", r#"{"installed_on_request":false}"#);
  fixture.write("brew/Caskroom/ghostty/1.2/app", "");
  fixture.write("brew/Caskroom/ghostty/.metadata/record", "");

  let packages = fixture.list("homebrew", &fixture.0.join("brew/bin/brew"), None);

  assert_eq!(packages, [entry(PackageKind::Formula, "wget", Some("1.25")), entry(PackageKind::Cask, "ghostty", Some("1.2"))]);
}

#[test]
fn npm_lists_global_packages_of_the_node_prefix() {
  let fixture = Fixture::new();
  let node = fixture.write("prefix/bin/node", "");
  let modules = if cfg!(windows) { "prefix/node_modules" } else { "prefix/lib/node_modules" };
  fixture.write(&format!("{modules}/npm/package.json"), r#"{"version":"11.0.0"}"#);
  fixture.write(&format!("{modules}/@scope/cli/package.json"), r#"{"version":"2.0.0"}"#);

  assert_eq!(fixture.list("node", &node, None), [entry(PackageKind::Package, "@scope/cli", Some("2.0.0"))]);
}

#[test]
fn bun_cargo_and_python_list_what_the_user_installed() {
  let fixture = Fixture::new();
  fixture.write(".bun/install/global/package.json", r#"{"dependencies":{"serve":"^14"}}"#);
  fixture.write(".bun/install/global/node_modules/serve/package.json", r#"{"version":"14.2.0"}"#);
  fixture.write(".bun/install/global/node_modules/dependency/package.json", r#"{"version":"1.0.0"}"#);
  fixture.write(".cargo/.crates2.json", r#"{"installs":{"cargo-edit 0.13.0 (registry+https://example.invalid)":{}}}"#);
  let site = if cfg!(target_os = "macos") { "Library/Python/3.9/lib/python/site-packages" } else { ".local/lib/python3.9/site-packages" };
  fixture.write(&format!("{site}/requests-2.32.0.dist-info/METADATA"), "");
  let binary = fixture.0.join("missing");

  assert_eq!(fixture.list("bun", &binary, None), [entry(PackageKind::Package, "serve", Some("14.2.0"))]);
  assert_eq!(fixture.list("rust", &binary, None), [entry(PackageKind::Package, "cargo-edit", Some("0.13.0"))]);
  assert_eq!(fixture.list("python", &binary, Some("3.9.6")), [entry(PackageKind::Package, "requests", Some("2.32.0"))]);
}

#[test]
fn agents_list_only_global_extensions() {
  let fixture = Fixture::new();
  fixture.write(
    ".claude/plugins/installed_plugins.json",
    r#"{"plugins":{"global@market":[{"scope":"user","version":"1.0.0"}],"local@market":[{"scope":"project","version":"1.0.0"}]}}"#,
  );
  fixture.write(".claude.json", r#"{"mcpServers":{"docs":{"env":{"TOKEN":"secret"}}}}"#);
  fixture.write(".claude/skills/group/review/SKILL.md", "");
  fixture.write(".codex/config.toml", "[plugins.\"pdf@bundled\"]\nenabled = true\n\n[mcp_servers.blender]\ncommand = \"blender\"\n");
  fixture.write(".codex/skills/.system/hidden/SKILL.md", "");
  let binary = fixture.0.join("missing");

  assert_eq!(
    fixture.list("claude", &binary, None),
    [entry(PackageKind::Plugin, "global", Some("1.0.0")), entry(PackageKind::Skill, "review", None), entry(PackageKind::McpServer, "docs", None)]
  );
  assert_eq!(fixture.list("codex", &binary, None), [entry(PackageKind::Plugin, "pdf", None), entry(PackageKind::McpServer, "blender", None)]);
}
