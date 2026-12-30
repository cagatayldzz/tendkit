use super::{
  components::{green, scroll_region},
  disk::size,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
  component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    h_flex,
    progress::Progress,
    v_flex, ActiveTheme, Disableable, Icon, Sizable,
  },
  *,
};
use gpui_kit_assets::IconName as Lucide;
use tendkit_i18n::{t, tf};
use tendkit_model::AppModel;
use tendkit_storage::{
  app_data,
  cleanup::{self, CleanupCandidate, CleanupKind},
};

struct CleanupRow {
  candidate: CleanupCandidate,
  selected: bool,
  moved: bool,
  error: Option<String>,
}

pub(super) struct DiskCleanup {
  model: Entity<AppModel>,
  rows: Vec<CleanupRow>,
  loading: bool,
  run: Option<CleanupRun>,
  error: Option<String>,
  skipped: usize,
  project_notice: Option<&'static str>,
  app_data_checked: bool,
}

struct CleanupRun {
  total: usize,
  attempted: usize,
  moved: usize,
  bytes: u64,
  current: Option<String>,
  stopping: bool,
  finished: bool,
}

fn category(kind: CleanupKind) -> &'static str {
  match kind {
    CleanupKind::BunCache => "cleanup.bun",
    CleanupKind::NpmCache => "cleanup.npm",
    CleanupKind::PipCache => "cleanup.pip",
    CleanupKind::UvCache => "cleanup.uv",
    CleanupKind::HomebrewCache => "cleanup.brew",
    CleanupKind::XcodeDerivedData => "cleanup.xcode",
    CleanupKind::RustTarget => "cleanup.rust",
    CleanupKind::NodeModules => "cleanup.node",
    CleanupKind::PythonEnvironment => "cleanup.python",
    CleanupKind::AppLeftover => "cleanup.app_leftover",
    CleanupKind::AppCache => "cleanup.app_cache",
  }
}

impl DiskCleanup {
  pub(super) fn new(proposals: Vec<CleanupCandidate>, model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
    let task = cx.background_executor().spawn(async move {
      let home = tendkit_storage::paths::home_dir();
      let (caches, skipped) = cleanup::discover_caches(&home);
      let mut candidates = cleanup::prepare(proposals.into_iter().filter(|candidate| candidate.kind != CleanupKind::BunCache).collect(), &home);
      candidates.extend(caches);
      candidates.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
      (candidates, skipped)
    });
    cx.spawn(async move |this, cx| {
      let (candidates, skipped) = task.await;
      let _ = this.update(cx, |this, cx| {
        this.loading = false;
        this.skipped = skipped;
        this.rows = candidates.into_iter().map(|candidate| CleanupRow { selected: false, candidate, moved: false, error: None }).collect();
        cx.notify();
      });
    })
    .detach();
    Self { model, rows: Vec::new(), loading: true, run: None, error: None, skipped: 0, project_notice: None, app_data_checked: false }
  }

  pub(super) fn is_busy(&self) -> bool {
    self.run.as_ref().is_some_and(|run| !run.finished) || self.loading
  }

  fn choose_project(&mut self, cx: &mut Context<Self>) {
    if self.is_busy() {
      return;
    }
    let receiver =
      cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some(t("cleanup.choose_project").into()) });
    let executor = cx.background_executor().clone();
    self.loading = true;
    self.project_notice = None;
    cx.notify();
    cx.spawn(async move |this, cx| {
      let selection = receiver.await;
      let result = match selection {
        Ok(Ok(Some(paths))) if !paths.is_empty() => {
          let project = paths[0].clone();
          Some(executor.spawn(async move { cleanup::discover_project(&project, &tendkit_storage::paths::home_dir()) }).await)
        }
        Ok(Ok(_)) => None,
        _ => Some(Err(String::new())),
      };
      let _ = this.update(cx, |this, cx| {
        this.loading = false;
        if let Some(result) = result {
          match result {
            Ok((candidates, skipped)) => {
              let added = this.add_candidates(candidates, skipped);
              this.project_notice = (added == 0).then_some("cleanup.project_empty");
            }
            Err(_) => this.project_notice = Some("cleanup.project_error"),
          }
        }
        cx.notify();
      });
    })
    .detach();
  }

  /// Add proposals that do not overlap listed ones, returning how many were new.
  fn add_candidates(&mut self, candidates: Vec<CleanupCandidate>, skipped: usize) -> usize {
    self.skipped += skipped;
    let mut added = 0;
    for candidate in candidates {
      if !self
        .rows
        .iter()
        .filter(|row| !row.moved)
        .any(|row| candidate.path.starts_with(&row.candidate.path) || row.candidate.path.starts_with(&candidate.path))
      {
        self.rows.push(CleanupRow { candidate, selected: false, moved: false, error: None });
        added += 1;
      }
    }
    added
  }

  /// Application data is read only on request, never as part of the overview.
  fn check_app_data(&mut self, cx: &mut Context<Self>) {
    if self.is_busy() {
      return;
    }
    self.loading = true;
    self.project_notice = None;
    let task = cx.background_executor().spawn(async { app_data::discover(&tendkit_storage::paths::home_dir()) });
    cx.spawn(async move |this, cx| {
      let (candidates, skipped) = task.await;
      let _ = this.update(cx, |this, cx| {
        this.loading = false;
        this.app_data_checked = true;
        let added = this.add_candidates(candidates, skipped);
        this.project_notice = (added == 0).then_some("cleanup.app_data_empty");
        cx.notify();
      });
    })
    .detach();
    cx.notify();
  }

  fn move_selected(&mut self, cx: &mut Context<Self>) {
    if self.is_busy() || self.model.read(cx).busy() || self.model.read(cx).disk.scanning {
      return;
    }
    let selected: Vec<_> =
      self.rows.iter().enumerate().filter(|(_, row)| row.selected && !row.moved).map(|(index, row)| (index, row.candidate.clone())).collect();
    if selected.is_empty() {
      return;
    }
    self.run = Some(CleanupRun { total: selected.len(), attempted: 0, moved: 0, bytes: 0, current: None, stopping: false, finished: false });
    self.error = None;
    let executor = cx.background_executor().clone();
    cx.spawn(async move |this, cx| {
      let prepared = executor.spawn(async { cleanup::invalidate_cache() }).await;
      if prepared.is_ok() {
        let home = tendkit_storage::paths::home_dir();
        for (index, candidate) in selected {
          let path = candidate.path.display().to_string();
          let proceed = this
            .update(cx, |this, cx| {
              let run = this.run.as_mut().expect("cleanup run remains active");
              if run.stopping {
                return false;
              }
              run.current = Some(path);
              cx.notify();
              true
            })
            .unwrap_or(false);
          if !proceed {
            break;
          }
          let home = home.clone();
          let result = executor.spawn(async move { cleanup::move_to_trash(&candidate, &home, crate::platform::trash_directory) }).await;
          let _ = this.update(cx, |this, cx| {
            let row = &mut this.rows[index];
            let run = this.run.as_mut().expect("cleanup run remains active");
            run.attempted += 1;
            match result {
              Ok(()) => {
                row.moved = true;
                row.selected = false;
                row.error = None;
                run.moved += 1;
                run.bytes = run.bytes.saturating_add(row.candidate.bytes);
              }
              Err(error) => row.error = Some(error),
            }
            cx.notify();
          });
        }
      }
      let _ = this.update(cx, |this, cx| {
        let run = this.run.as_mut().expect("cleanup run remains active");
        run.finished = true;
        run.current = None;
        this.error = prepared.err();
        if this.error.is_none() {
          this.model.update(cx, |model, cx| model.invalidate_disk_index(cx));
        }
        cx.notify();
      });
    })
    .detach();
    cx.notify();
  }

  fn run_status(&self, run: &CleanupRun, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let title = if run.finished {
      tf(
        "cleanup.run_result",
        &[
          ("size", &size(run.bytes)),
          ("moved", &run.moved.to_string()),
          ("failed", &(run.attempted - run.moved).to_string()),
          ("remaining", &(run.total - run.attempted).to_string()),
        ],
      )
    } else if run.stopping {
      t("cleanup.stopping")
    } else {
      tf("cleanup.progress_count", &[("count", &run.attempted.to_string()), ("total", &run.total.to_string()), ("size", &size(run.bytes))])
    };
    v_flex()
      .gap_2()
      .child(
        h_flex()
          .gap_3()
          .child(Icon::new(if run.finished { Lucide::ClipboardList } else { Lucide::Trash }).size(px(18.)).text_color(theme.blue))
          .child(div().flex_1().text_sm().font_weight(FontWeight::SEMIBOLD).child(title))
          .child(
            Button::new("cleanup-run-action")
              .outline()
              .small()
              .label(t(if run.finished { "cleanup.dismiss" } else { "disk.stop" }))
              .disabled(run.stopping && !run.finished)
              .on_click(cx.listener(|this, _, _, cx| {
                if let Some(run) = &mut this.run {
                  if run.finished {
                    this.run = None;
                  } else {
                    run.stopping = true;
                  }
                  cx.notify();
                }
              })),
          ),
      )
      .when_some(run.current.as_ref(), |view, path| view.child(div().truncate().text_xs().text_color(theme.muted_foreground).child(path.clone())))
      .when(!run.finished, |view| {
        view.child(
          Progress::new("cleanup-move-progress").value(run.attempted as f32 / run.total as f32 * 100.).accessibility_label(t("cleanup.moving")),
        )
      })
  }
}

impl DiskCleanup {
  pub(super) fn render_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
    let model = self.model.read(cx);
    let locked = self.is_busy() || model.busy() || model.disk.scanning;
    v_flex()
      .gap_1()
      .child(
        Button::new("cleanup-project")
          .ghost()
          .w_full()
          .icon(Lucide::FolderPlus)
          .label(t("cleanup.choose_project"))
          .disabled(locked)
          .on_click(cx.listener(|this, _, _, cx| this.choose_project(cx))),
      )
      .when(cfg!(target_os = "macos"), |controls| {
        controls.child(
          Button::new("cleanup-app-data")
            .ghost()
            .w_full()
            .icon(Lucide::AppWindow)
            .label(t("cleanup.check_app_data"))
            .disabled(locked || self.app_data_checked)
            .on_click(cx.listener(|this, _, _, cx| this.check_app_data(cx))),
        )
      })
  }
}

impl Render for DiskCleanup {
  fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let model = self.model.read(cx);
    let locked = self.is_busy() || model.busy() || model.disk.scanning;
    let capacity = model.disk.index.as_ref().and_then(|index| index.report(&index.root)).and_then(|report| report.capacity);
    let available = self.rows.iter().filter(|row| !row.moved).fold(0_u64, |total, row| total.saturating_add(row.candidate.bytes));
    let selected = self.rows.iter().filter(|row| row.selected && !row.moved).count();
    let bytes = self.rows.iter().filter(|row| row.selected && !row.moved).fold(0_u64, |total, row| total.saturating_add(row.candidate.bytes));
    let mut body = v_flex()
      .p_5()
      .gap_4()
      .child(
        v_flex()
          .gap_1()
          .child(div().text_size(px(26.)).font_weight(FontWeight::SEMIBOLD).text_color(green()).child(if self.loading && self.rows.is_empty() {
            "—".into()
          } else {
            size(available)
          }))
          .when_some(capacity, |summary, (total, _, free)| {
            summary.child(
              div().text_xs().text_color(theme.muted_foreground).child(tf("cleanup.free_of", &[("free", &size(free)), ("total", &size(total))])),
            )
          }),
      )
      .when(model.disk.error.is_some(), |view| view.child(component::alert::Alert::error("cleanup-index-error", t("disk.error"))))
      .when(self.skipped > 0, |view| {
        view.child(div().text_xs().text_color(theme.muted_foreground).child(tf("cleanup.skipped", &[("count", &self.skipped.to_string())])))
      })
      .when_some(self.project_notice, |view, notice| view.child(div().text_sm().child(t(notice))))
      .when(self.loading, |view| view.child(div().text_sm().child(t("cleanup.loading"))))
      .when(!self.loading && self.rows.is_empty(), |view| view.child(div().text_sm().child(t("cleanup.empty"))));

    let mut rows: Vec<_> = self.rows.iter().enumerate().collect();
    rows.sort_by(|(_, a), (_, b)| b.candidate.bytes.cmp(&a.candidate.bytes).then_with(|| a.candidate.path.cmp(&b.candidate.path)));
    let mut list = v_flex().rounded(px(10.)).border_1().border_color(theme.border);
    for (position, (index, row)) in rows.into_iter().enumerate() {
      let path = row.candidate.path.clone();
      let path_tip = path.to_string_lossy().into_owned();
      let description = match row.candidate.kind {
        CleanupKind::HomebrewCache | CleanupKind::XcodeDerivedData => "cleanup.manual_cache_effect",
        CleanupKind::AppLeftover => "cleanup.leftover_effect",
        CleanupKind::AppCache => "cleanup.app_cache_effect",
        kind if kind.recommended() => "cleanup.cache_effect",
        _ => "cleanup.environment_effect",
      };
      let tip = format!("{path_tip}\n{}", t(description));
      list = list.child(
        v_flex()
          .min_w_0()
          .gap_1()
          .px_3()
          .py_2()
          .when(position > 0, |item| item.border_t_1().border_color(theme.border))
          .child(
            h_flex()
              .gap_3()
              .child(
                Checkbox::new(SharedString::from(format!("cleanup-select-{index}")))
                  .checked(row.selected)
                  .disabled(locked || row.moved)
                  .accessibility_label(tf("cleanup.select_path", &[("path", &path_tip)]))
                  .on_click(cx.listener(move |this, selected, _, cx| {
                    this.rows[index].selected = *selected;
                    cx.notify();
                  })),
              )
              .child(
                v_flex()
                  .id(SharedString::from(format!("cleanup-info-{index}")))
                  .gap_1()
                  .min_w_0()
                  .flex_1()
                  .child(
                    h_flex()
                      .gap_2()
                      .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(t(category(row.candidate.kind))))
                      .when(!row.candidate.kind.recommended(), |title| {
                        title.child(div().text_xs().text_color(super::components::orange()).child(t("cleanup.review_filter")))
                      }),
                  )
                  .child(div().text_xs().text_color(theme.muted_foreground).truncate().child(path_tip))
                  .tooltip(move |window, cx| component::tooltip::Tooltip::new(tip.clone()).build(window, cx)),
              )
              .child(div().text_sm().child(if row.moved { t("cleanup.moved") } else { size(row.candidate.bytes) }))
              .child(
                Button::new(SharedString::from(format!("cleanup-reveal-{index}")))
                  .ghost()
                  .small()
                  .icon(Lucide::FolderOpen)
                  .disabled(row.moved)
                  .tooltip(t(if cfg!(target_os = "macos") { "disk.reveal" } else { "disk.reveal_other" }))
                  .accessibility_label(t(if cfg!(target_os = "macos") { "disk.reveal" } else { "disk.reveal_other" }))
                  .on_click(move |_, _, cx| cx.reveal_path(&path)),
              ),
          )
          .when_some(row.error.as_ref(), |item, error| {
            item.child(div().pl(px(28.)).text_xs().text_color(theme.danger).child(tf("cleanup.item_error", &[("error", error)])))
          }),
      );
    }
    if !self.rows.is_empty() {
      body = body.child(list);
    }

    v_flex().flex_1().min_h_0().w_full().child(scroll_region("cleanup-body", body, window, cx)).child(
      v_flex()
        .px_5()
        .py_3()
        .gap_2()
        .border_t_1()
        .border_color(theme.border)
        .when_some(self.run.as_ref(), |view, run| view.child(self.run_status(run, cx)))
        .when_some(self.error.as_ref(), |view, error| {
          view.child(div().text_sm().text_color(theme.danger).child(tf("cleanup.item_error", &[("error", error)])))
        })
        .child(
          h_flex()
            .gap_3()
            .child(
              v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                  div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(tf("cleanup.selected", &[("count", &selected.to_string()), ("size", &size(bytes))])),
                )
                .when(selected > 0, |summary| summary.child(div().text_xs().text_color(theme.muted_foreground).child(t("cleanup.trash_note")))),
            )
            .child(Button::new("cleanup-recommended").ghost().label(t("cleanup.recommended")).disabled(locked).on_click(cx.listener(
              |this, _, _, cx| {
                for row in &mut this.rows {
                  row.selected = !row.moved && row.candidate.kind.recommended();
                }
                cx.notify();
              },
            )))
            .child(
              Button::new("cleanup-trash")
                .danger()
                .icon(Lucide::Trash)
                .label(t("cleanup.trash"))
                .disabled(locked || selected == 0)
                .on_click(cx.listener(|this, _, _, cx| this.move_selected(cx))),
            ),
        ),
    )
  }
}
