use super::*;
use tendkit_protocol::{Installation, StepAction};

struct FakeSteps {
  state: Snapshot,
  calls: Vec<String>,
  fail: bool,
  cancel: bool,
  leave_installation: bool,
}

impl StepRunner for FakeSteps {
  fn snapshot(&mut self) -> Snapshot {
    self.state.clone()
  }

  fn run(&mut self, step: &InstallStep, _: &Snapshot, control: &Control, _: &mut Sink) -> Result<(), String> {
    self.calls.push(step.id.clone());
    if self.cancel {
      control.cancelled.store(true, Ordering::SeqCst);
      return Err("Operation cancelled".into());
    }
    if self.fail {
      return Err("Fake command failed".into());
    }
    if step.action == StepAction::Remove {
      if !self.leave_installation {
        self.state.get_mut(&step.id).unwrap().remove(0);
      }
      return Ok(());
    }
    self.state.insert(
      step.id.clone(),
      vec![Installation { path: "/fake/bin/tool".into(), version: Some(step.target.clone()), source: "Native".into(), error: None }],
    );
    Ok(())
  }
}

fn plan() -> InstallPlan {
  InstallPlan {
    selected: vec!["bun".into(), "opencommit".into()],
    configure_shell: false,
    package: None,
    shell_files: vec![],
    shell_paths: vec![],
    steps: [("bun", vec![]), ("opencommit", vec!["bun".into()])]
      .into_iter()
      .map(|(id, dependencies)| InstallStep {
        id: id.into(),
        title: id.into(),
        action: StepAction::Install,
        target: "1.0.0".into(),
        recipe: Recipe::Bun,
        before: None,
        dependencies,
      })
      .collect(),
  }
}

fn run(fail: bool, cancel: bool) -> (FakeSteps, Vec<serde_json::Value>, usize) {
  let mut runner = FakeSteps { state: Snapshot::new(), calls: vec![], fail, cancel, leave_installation: false };
  let mut events = vec![];
  let (_, _, completed) = execute_steps(
    &plan(),
    Snapshot::new(),
    &Control::default(),
    &mut |kind, data| {
      if kind == "step_finished" {
        events.push(data);
      }
      Ok(())
    },
    &mut runner,
  )
  .unwrap();
  (runner, events, completed)
}

#[test]
fn dependency_failure_blocks_dependents_without_running_them() {
  let (runner, events, completed) = run(true, false);
  assert_eq!(runner.calls, ["bun"]);
  assert_eq!(events[0]["status"], "failed");
  assert_eq!(events[1]["status"], "blocked");
  assert_eq!(completed, 2);
}

#[test]
fn cancellation_does_not_start_another_step() {
  let (runner, events, completed) = run(false, true);
  assert_eq!(runner.calls, ["bun"]);
  assert_eq!(events[0]["status"], "cancelled");
  assert_eq!(completed, 1);
}

#[test]
fn successful_commands_are_verified_before_dependents_run() {
  let (runner, events, completed) = run(false, false);
  assert_eq!(runner.calls, ["bun", "opencommit"]);
  assert!(events.iter().all(|event| event["status"] == "succeeded"));
  assert_eq!(completed, 2);
}

#[test]
fn dependency_refresh_uses_homebrew_freshness_but_explicit_refresh_is_forced() {
  assert_eq!(homebrew_refresh_args(false), ["update", "--auto-update"]);
  assert_eq!(homebrew_refresh_args(true), ["update"]);
}

#[test]
fn removal_verifies_the_selected_installation_and_reports_any_fallback() {
  let installed = |path: &str| Installation { path: path.into(), version: Some("1.2.3".into()), source: "Fixture".into(), error: None };
  let selected = installed("/fixture/bin/bun");
  let fallback = installed("/alternate/bin/bun");
  let initial = Snapshot::from([("bun".into(), vec![selected.clone(), fallback.clone()])]);
  let mut plan = plan();
  plan.selected.truncate(1);
  plan.steps.truncate(1);
  plan.steps[0].action = StepAction::Remove;
  plan.steps[0].before = Some(selected.clone());

  for (leave_installation, expected_status, expected_after) in [(false, "succeeded", &fallback), (true, "failed", &selected)] {
    let mut events = Vec::new();
    let mut runner = FakeSteps { state: initial.clone(), calls: vec![], fail: false, cancel: false, leave_installation };
    let (_, failed, completed) = execute_steps(
      &plan,
      initial.clone(),
      &Control::default(),
      &mut |kind, data| {
        if kind == "step_finished" {
          events.push(data);
        }
        Ok(())
      },
      &mut runner,
    )
    .unwrap();
    assert_eq!(runner.calls, ["bun"]);
    assert_eq!(completed, 1);
    assert_eq!(failed.contains("bun"), leave_installation);
    assert_eq!(events[0]["status"], expected_status);
    assert_eq!(events[0]["after"]["path"], expected_after.path);
  }
}
