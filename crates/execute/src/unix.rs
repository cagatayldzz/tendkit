// The single-engine lock uses flock.
#![allow(unsafe_code)]

#[path = "artifact.rs"]
mod artifact;

use serde_json::json;
use std::{
  cell::Cell,
  collections::BTreeSet,
  env,
  fs::{self, OpenOptions},
  os::{
    fd::AsRawFd,
    unix::fs::{DirBuilderExt, OpenOptionsExt},
  },
  path::{Path, PathBuf},
  sync::atomic::{AtomicU64, Ordering},
  thread,
  time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tendkit_detect::{primary, snapshot, Snapshot, TOOLS};
use tendkit_plan::{build_plan, build_removal_plan, current_enough, emit_tools, validate_package, PATH_SOURCES};
use tendkit_process::{cancel_on_sigterm, command, curl, home, Control, Sink};
use tendkit_protocol::{InstallPlan, InstallStep, Recipe, StepAction};
use tendkit_shellrc as shell;

struct WorkDir(PathBuf, Cell<bool>);
impl WorkDir {
  fn new() -> Result<Self, String> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = env::temp_dir().join(format!("tendkit-{}-{stamp}-{serial}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&path).map_err(|e| e.to_string())?;
    Ok(Self(path, Cell::new(false)))
  }
}

impl Drop for WorkDir {
  fn drop(&mut self) {
    if !self.1.get() {
      let _ = fs::remove_dir_all(&self.0);
    }
  }
}

fn support_dir() -> Result<PathBuf, String> {
  Ok(home()?.join("Library/Application Support").join(tendkit_product::NAME))
}

fn binary(state: &Snapshot, id: &str) -> Result<PathBuf, String> {
  primary(state, id)
    .filter(|i| i.version.is_some())
    .map(|i| PathBuf::from(&i.path))
    .ok_or_else(|| format!("{id} was not found or could not be verified"))
}

fn valid_homebrew_signature(signature: &str) -> bool {
  signature.contains("signed by a certificate trusted by")
    && signature.lines().any(|line| line.trim() == "1. Developer ID Installer: Patrick Linnane (927JGANW46)")
}

fn install_homebrew(plan: &InstallPlan, work: &WorkDir, control: &Control, sink: &mut Sink) -> Result<(), String> {
  if !cfg!(target_arch = "aarch64") {
    return Err("The Homebrew package installer requires Apple Silicon".into());
  }
  let package = plan.package.as_ref().ok_or("Homebrew package information is missing")?;
  validate_package(package)?;
  let path = work.0.join("Homebrew.pkg");
  curl(&package.url, Some(&path), control, sink)?;
  let hash = command(
    Path::new("/usr/bin/shasum"),
    &["-a".into(), "256".into(), path.to_string_lossy().into_owned()],
    control,
    sink,
    false,
    Duration::from_secs(60),
    &[],
  )?;
  if hash.split_whitespace().next() != Some(&package.sha256) {
    return Err("Homebrew package checksum does not match".into());
  }
  let signature = command(
    Path::new("/usr/sbin/pkgutil"),
    &["--check-signature".into(), path.to_string_lossy().into_owned()],
    control,
    sink,
    false,
    Duration::from_secs(60),
    &[],
  )?;
  if !valid_homebrew_signature(&signature) {
    return Err("Could not verify the Homebrew package signature".into());
  }
  sink("log", json!({"message": signature}))?;
  // Installer is an external process: keep its package alive if the GUI cancels
  // or disappears while Installer may still be reading from it.
  work.1.set(true);
  sink(
    "external_action_required",
    json!({"id": "homebrew", "path": path, "message": "Complete the Homebrew installation in macOS Installer, then click Verify and Continue."}),
  )?;
  let start = Instant::now();
  while !control.acknowledged.swap(false, Ordering::SeqCst) {
    control.check()?;
    if start.elapsed() > Duration::from_secs(1800) {
      return Err("Timed out waiting for Installer".into());
    }
    thread::sleep(Duration::from_millis(100));
  }
  binary(&snapshot(), "homebrew")?;
  work.1.set(false);
  Ok(())
}

fn homebrew_refresh_args(explicit: bool) -> Vec<String> {
  if explicit {
    vec!["update".into()]
  } else {
    vec!["update".into(), "--auto-update".into()]
  }
}

fn remove_step(step: &InstallStep, state: &Snapshot, control: &Control, sink: &mut Sink) -> Result<(), String> {
  let path = Path::new(&step.before.as_ref().ok_or("Installation is missing from the removal plan")?.path);
  let timeout = Duration::from_secs(1800);
  match &step.recipe {
    Recipe::Brew { package, cask } => {
      let brew = binary(state, "homebrew")?;
      let prefix = command(&brew, &["--prefix".into()], control, sink, false, Duration::from_secs(30), &[])?;
      let prefix = Path::new(prefix.trim());
      if !prefix.is_absolute() {
        return Err("Homebrew did not report a valid prefix.".into());
      }
      let root = prefix.join(if *cask { "Caskroom" } else { "Cellar" }).join(package);
      let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
      if !fs::canonicalize(path).is_ok_and(|real| real.starts_with(&root))
        && !path.parent().and_then(|parent| fs::canonicalize(parent).ok()).is_some_and(|parent| parent.starts_with(&root))
      {
        return Err("The selected installation belongs to a different Homebrew prefix.".into());
      }
      let args = ["uninstall".into(), if *cask { "--cask" } else { "--formula" }.into(), package.clone()];
      command(&brew, &args, control, sink, true, timeout, &[]).map(|_| ())
    }
    Recipe::Bun | Recipe::Codex | Recipe::Claude { .. } => {
      control.check()?;
      fs::remove_file(path).map_err(|e| e.to_string())
    }
    Recipe::Rustup => {
      let rustup = path.with_file_name("rustup");
      let args = ["self".into(), "uninstall".into(), "--yes".into(), "--no-modify-path".into()];
      command(&rustup, &args, control, sink, true, timeout, &[]).map(|_| ())
    }
    Recipe::NpmGlobal { package } => {
      let prefix = path.parent().and_then(Path::parent).and_then(Path::to_str).ok_or("Invalid npm prefix")?;
      let args = ["uninstall".into(), "--global".into(), "--ignore-scripts".into(), "--prefix".into(), prefix.into(), package.clone()];
      command(&binary(state, "npm")?, &args, control, sink, true, timeout, &[]).map(|_| ())
    }
    _ => Err("This installation cannot be removed by TendKit.".into()),
  }
}

/// A running managed app-server keeps serving the previous release after the binary is replaced,
/// which leaves new clients stuck on "Reconnecting to server...". Move it to the new release.
fn refresh_codex_daemon(codex: &Path, control: &Control, sink: &mut Sink) {
  let version = command(codex, &["app-server".into(), "daemon".into(), "version".into()], control, sink, false, Duration::from_secs(30), &[]);
  let running =
    version.ok().and_then(|output| serde_json::from_str::<serde_json::Value>(&output).ok()).is_some_and(|value| value["status"] == "running");
  if !running {
    return;
  }
  let args = ["app-server".into(), "daemon".into(), "update".into(), "--from-cli".into(), "--yes".into()];
  // Best effort: the tool itself is already installed, so a failed refresh must not fail the step.
  let _ = command(codex, &args, control, sink, true, Duration::from_secs(120), &[]);
}

fn run_step(step: &InstallStep, plan: &InstallPlan, work: &WorkDir, state: &Snapshot, control: &Control, sink: &mut Sink) -> Result<(), String> {
  if step.action == StepAction::Remove {
    return remove_step(step, state, control, sink);
  }
  let timeout = Duration::from_secs(1800);
  match &step.recipe {
    Recipe::Homebrew if step.before.is_none() => install_homebrew(plan, work, control, sink),
    Recipe::Homebrew => {
      let args = homebrew_refresh_args(plan.selected.iter().any(|id| id == "homebrew"));
      command(
        &binary(state, "homebrew")?,
        &args,
        control,
        sink,
        true,
        timeout,
        &[("HOMEBREW_NO_AUTO_UPDATE", ""), ("HOMEBREW_AUTO_UPDATE_SECS", "3600")],
      )
      .map(|_| ())
    }
    Recipe::Brew { package, cask } => {
      let brew = binary(state, "homebrew")?;
      let info = command(
        &brew,
        &["info".into(), "--json=v2".into(), if *cask { "--cask" } else { "--formula" }.into(), package.clone()],
        control,
        sink,
        false,
        Duration::from_secs(120),
        &[("HOMEBREW_NO_AUTO_UPDATE", "1")],
      )?;
      let info: serde_json::Value = serde_json::from_str(&info).map_err(|e| e.to_string())?;
      let available = if *cask { info["casks"][0]["version"].as_str() } else { info["formulae"][0]["versions"]["stable"].as_str() };
      if available != Some(step.target.as_str()) {
        return Err("The package target version changed. Create a new plan.".into());
      }
      let mut args = vec![if step.before.is_some() { "upgrade" } else { "install" }.into()];
      if *cask {
        args.push("--cask".into());
      }
      args.push(package.clone());
      command(&brew, &args, control, sink, true, timeout, &[("HOMEBREW_NO_AUTO_UPDATE", "1")]).map(|_| ())
    }
    Recipe::Bun | Recipe::Codex | Recipe::Claude { .. } => {
      let destination = match step.recipe {
        Recipe::Bun => home()?.join(".bun/bin/bun"),
        _ => step.before.as_ref().map(|i| PathBuf::from(&i.path)).unwrap_or(home()?.join(".local/bin/codex")),
      };
      artifact::install(step, &work.0, &destination, &mut artifact::SystemRunner { control, sink })?;
      if matches!(step.recipe, Recipe::Codex) {
        refresh_codex_daemon(&destination, control, sink);
      }
      Ok(())
    }

    Recipe::Rustup => {
      // The proxy binaries and rustup itself live side by side in CARGO_HOME/bin.
      let rustc = binary(state, "rust")?;
      let rustup = rustc.parent().map(|dir| dir.join("rustup")).filter(|path| path.is_file()).ok_or("rustup was not found next to rustc")?;
      let args = vec!["update".into(), "stable".into(), "--no-self-update".into()];
      // The cleared environment would otherwise make rustup fall back to ~/.rustup,
      // a different toolchain set than the one the plan was built from.
      let custom: Vec<(&str, String)> = ["RUSTUP_HOME", "CARGO_HOME"]
        .into_iter()
        .filter_map(|key| env::var(key).ok().filter(|value| Path::new(value).is_absolute()).map(|value| (key, value)))
        .collect();
      let extra: Vec<(&str, &str)> = custom.iter().map(|(key, value)| (*key, value.as_str())).collect();
      command(&rustup, &args, control, sink, true, timeout, &extra).map(|_| ())
    }

    Recipe::NpmGlobal { .. } => Err("Invalid installation recipe".into()),
  }
}

pub fn execute(plan: InstallPlan, request_id: &str, sink: &mut Sink) -> Result<(), String> {
  if !cfg!(target_os = "macos") {
    return Err("Tool installation is currently supported on macOS only.".into());
  }
  if unsafe { libc::getuid() } == 0 {
    return Err("Run the application as a regular user.".into());
  }
  cancel_on_sigterm();
  let support = support_dir()?;
  fs::create_dir_all(&support).map_err(|e| e.to_string())?;
  let lock =
    OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(support.join("run.lock")).map_err(|e| e.to_string())?;
  if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
    return Err("Another TendKit installation is already running.".into());
  }
  let control = Control::listen(request_id.to_owned());
  let state = snapshot();
  let expected = if plan.is_removal() {
    build_removal_plan(&plan.selected, &state)
  } else {
    build_plan(&plan.selected, plan.configure_shell, &state, plan.package.clone(), |id, _| {
      plan.steps.iter().find(|s| s.id == id).map(|s| s.target.clone()).ok_or("A plan step is missing".into())
    })
  }?;
  if expected != plan {
    return Err("The installation environment changed. No operation was started. Create a new plan.".into());
  }
  let work = WorkDir::new()?;
  let (mut state, mut failed, completed) = execute_steps(&plan, state, &control, sink, &mut SystemSteps { plan: &plan, work: &work })?;
  if plan.configure_shell && control.check().is_ok() {
    sink("step_started", json!({"id": "shell", "message": "Terminal PATH settings"}))?;
    let blocked = !failed.is_empty();
    let result = if blocked {
      Err("Existing PATH settings were preserved because earlier steps did not complete.".into())
    } else {
      configure_shell(&plan, &state, &failed, &support.join("backups"), sink)
    };
    if result.is_err() {
      failed.insert("shell".into());
    }
    sink(
      "step_finished",
      json!({"id": "shell", "status": if blocked { "blocked" } else if result.is_ok() { "succeeded" } else { "failed" }, "message": result.err()}),
    )?;
  }
  let status = if control.check().is_err() {
    "cancelled"
  } else if failed.is_empty() {
    "succeeded"
  } else {
    "failed"
  };
  if status == "cancelled" {
    state = snapshot();
  }
  emit_tools(&state, sink)?;
  sink("run_finished", json!({"status": status, "completed": completed}))
}

trait StepRunner {
  fn snapshot(&mut self) -> Snapshot;

  fn run(&mut self, step: &InstallStep, state: &Snapshot, control: &Control, sink: &mut Sink) -> Result<(), String>;
}

struct SystemSteps<'a> {
  plan: &'a InstallPlan,
  work: &'a WorkDir,
}

impl StepRunner for SystemSteps<'_> {
  fn snapshot(&mut self) -> Snapshot {
    snapshot()
  }

  fn run(&mut self, step: &InstallStep, state: &Snapshot, control: &Control, sink: &mut Sink) -> Result<(), String> {
    run_step(step, self.plan, self.work, state, control, sink)
  }
}

fn execute_steps(
  plan: &InstallPlan,
  mut state: Snapshot,
  control: &Control,
  sink: &mut Sink,
  runner: &mut impl StepRunner,
) -> Result<(Snapshot, BTreeSet<String>, usize), String> {
  let mut failed = BTreeSet::new();
  let mut completed = 0;
  for step in &plan.steps {
    if control.check().is_err() {
      break;
    }
    if step.dependencies.iter().any(|d| failed.contains(d)) {
      failed.insert(step.id.clone());
      sink("step_finished", json!({"id": step.id, "status": "blocked", "message": "A required dependency could not be installed"}))?;
      completed += 1;
      continue;
    }
    sink("step_started", json!({"id": step.id, "message": step.title}))?;
    let result = if step.action.is_skip() { Ok(()) } else { runner.run(step, &state, control, sink) };
    if control.check().is_ok() {
      state = runner.snapshot();
    }
    let after = primary(&state, &step.id);
    let verified = result.and_then(|_| {
      if step.action == StepAction::Remove {
        let before = step.before.as_ref().ok_or("Installation is missing from the removal plan")?;
        if control.check().is_ok()
          && state.get(&step.id).is_some_and(|installations| installations.iter().any(|installation| installation.path == before.path))
        {
          return Err("The selected installation is still present.".into());
        }
        return control.check();
      }
      let installed = after.and_then(|i| i.version.as_deref()).ok_or("Could not verify the installed version")?;
      if step.id != "homebrew" && !current_enough(installed, &step.target) {
        return Err(format!("Expected version {}, found {installed}. Check PATH and the package source.", step.target));
      }
      if step.id == "node" {
        binary(&state, "npm")?;
      }
      Ok(())
    });
    let status = if verified.is_ok() {
      if step.action.is_skip() {
        "skipped"
      } else {
        "succeeded"
      }
    } else if control.check().is_err() {
      "cancelled"
    } else {
      "failed"
    };
    if verified.is_err() {
      failed.insert(step.id.clone());
    }
    sink("step_finished", json!({"id": step.id, "status": status, "before": step.before, "after": after, "message": verified.err()}))?;
    completed += 1;
  }
  Ok((state, failed, completed))
}

fn configure_shell(plan: &InstallPlan, state: &Snapshot, failed: &BTreeSet<String>, backups: &Path, sink: &mut Sink) -> Result<(), String> {
  let mut paths = Vec::new();
  // Preserve previously configured TendKit paths and add only verified tools.
  for tool in TOOLS {
    if failed.contains(tool.id) {
      continue;
    }
    if let Some(installation) = primary(state, tool.id).filter(|i| i.version.is_some() && PATH_SOURCES.contains(&i.source.as_str())) {
      if let Some(parent) = Path::new(&installation.path).parent() {
        let path = parent.to_string_lossy().into_owned();
        if plan.shell_paths.contains(&path) && !paths.contains(&path) {
          paths.push(path);
        }
      }
    }
  }
  if paths.is_empty() {
    return Ok(());
  }
  for file in &plan.shell_files {
    let updated = shell::update(Path::new(file), &paths, backups)?;
    sink(
      "log",
      json!({"message": format!("{file}: {}", if updated { format!("backed up to {} and PATH updated", backups.display()) } else { "PATH is already configured".into() })}),
    )?;
  }
  Ok(())
}

#[cfg(test)]
#[path = "../tests/execution.rs"]
mod tests;
