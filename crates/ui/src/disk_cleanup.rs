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
    input::{Input, InputEvent, InputState},
    progress::Progress,
    tag::Tag,
    v_flex, ActiveTheme, Disableable, Icon, IconName, Sizable,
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
  search: Entity<InputState>,
  filter: Option<bool>,
  inspected: Option<usize>,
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum CleanupGroup {
  Build,
  Download,
  Environment,
  Application,
}

impl CleanupGroup {
  fn of(kind: CleanupKind) -> Self {
    match kind {
      CleanupKind::RustTarget | CleanupKind::XcodeDerivedData => Self::Build,
      CleanupKind::NodeModules | CleanupKind::PythonEnvironment => Self::Environment,
      CleanupKind::AppLeftover | CleanupKind::AppCache => Self::Application,
      _ => Self::Download,
    }
  }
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
  pub(super) fn new(proposals: Vec<CleanupCandidate>, model: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
    let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("cleanup.search")));
    cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify()).detach();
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
    Self {
      model,
      rows: Vec::new(),
      loading: true,
      run: None,
      search,
      filter: None,
      inspected: None,
      error: None,
      skipped: 0,
      project_notice: None,
      app_data_checked: false,
    }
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
              this.project_notice = Some(if added == 0 { "cleanup.project_empty" } else { "cleanup.project_added" });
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
        this.project_notice = Some(if added == 0 { "cleanup.app_data_empty" } else { "cleanup.app_data_added" });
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
    let theme = cx.theme().clone();
    let model = self.model.read(cx);
    let locked = self.is_busy() || model.busy() || model.disk.scanning;
    let selected = self.rows.iter().any(|row| row.selected && !row.moved);
    v_flex()
      .gap_2()
      .child(Input::new(&self.search).prefix(Icon::new(IconName::Search).small()).cleanable(true))
      .child(v_flex().gap_1().children(
        [(None, "cleanup.filter_all"), (Some(true), "cleanup.recommended_filter"), (Some(false), "cleanup.review_filter")].map(|(filter, key)| {
          Button::new(key)
            .ghost()
            .w_full()
            .accessibility_label(t(key))
            .child(div().flex_1().text_left().child(t(key)))
            .when(self.filter == filter, |button| button.bg(theme.tab_active).text_color(theme.tab_active_foreground))
            .on_click(cx.listener(move |this, _, _, cx| {
              this.filter = filter;
              cx.notify();
            }))
        }),
      ))
      .child(div().h_px().bg(theme.border))
      .child(
        Button::new("cleanup-project")
          .outline()
          .w_full()
          .icon(Lucide::FolderPlus)
          .label(t("cleanup.choose_project"))
          .disabled(locked)
          .on_click(cx.listener(|this, _, _, cx| this.choose_project(cx))),
      )
      .when(cfg!(target_os = "macos"), |controls| {
        controls.child(
          Button::new("cleanup-app-data")
            .outline()
            .w_full()
            .icon(Lucide::AppWindow)
            .label(t("cleanup.check_app_data"))
            .disabled(locked || self.app_data_checked)
            .on_click(cx.listener(|this, _, _, cx| this.check_app_data(cx))),
        )
      })
      .child(Button::new("cleanup-recommended").ghost().w_full().label(t("cleanup.recommended")).disabled(locked).on_click(cx.listener(
        |this, _, _, cx| {
          for row in &mut this.rows {
            row.selected = !row.moved && row.candidate.kind.recommended();
          }
          cx.notify();
        },
      )))
      .child(Button::new("cleanup-clear").ghost().w_full().label(t("cleanup.clear")).disabled(locked || !selected).on_click(cx.listener(
        |this, _, _, cx| {
          for row in &mut this.rows {
            row.selected = false;
          }
          cx.notify();
        },
      )))
  }
}

impl Render for DiskCleanup {
  fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let model = self.model.read(cx);
    let locked = self.is_busy() || model.busy() || model.disk.scanning;
    let disk_report = model.disk.index.as_ref().and_then(|index| index.report(&index.root));
    let capacity = disk_report.and_then(|report| report.capacity);
    let query = self.search.read(cx).value().trim().to_lowercase();
    let mut shown = 0;
    let mut shown_selected = 0;
    let mut candidate_bytes = [0_u64; 2];
    for row in self.rows.iter().filter(|row| !row.moved) {
      let bucket = usize::from(!row.candidate.kind.recommended());
      candidate_bytes[bucket] = candidate_bytes[bucket].saturating_add(row.candidate.bytes);
    }
    let available = candidate_bytes[0].saturating_add(candidate_bytes[1]);
    let selected = self.rows.iter().filter(|row| row.selected && !row.moved).count();
    let bytes = self.rows.iter().filter(|row| row.selected && !row.moved).fold(0_u64, |total, row| total.saturating_add(row.candidate.bytes));
    let mut body = v_flex()
      .p_5()
      .gap_4()
      .child(
        h_flex()
          .gap_5()
          .p_4()
          .rounded(px(12.))
          .bg(theme.group_box)
          .border_1()
          .border_color(theme.border)
          .child(
            v_flex()
              .flex_1()
              .min_w_0()
              .gap_1()
              .child(div().text_xs().text_color(theme.muted_foreground).child(t("cleanup.available")))
              .child(div().text_size(px(26.)).font_weight(FontWeight::SEMIBOLD).text_color(green()).child(if self.loading && self.rows.is_empty() {
                "—".into()
              } else {
                size(available)
              }))
              .when(available > 0, |summary| {
                summary.child(
                  h_flex().gap_3().flex_wrap().text_xs().text_color(theme.muted_foreground).children(
                    ["cleanup.recommended_filter", "cleanup.review_filter"]
                      .into_iter()
                      .zip(candidate_bytes)
                      .map(|(key, bytes)| div().child(format!("{} · {}", t(key), size(bytes)))),
                  ),
                )
              }),
          )
          .when_some(capacity, |row, (total, used, free)| {
            row.child(
              v_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(div().text_sm().child(tf("cleanup.free_of", &[("free", &size(free)), ("total", &size(total))])))
                .child(
                  Progress::new("disk-capacity")
                    .small()
                    .value(if total == 0 { 0. } else { (used as f64 / total as f64 * 100.).clamp(0., 100.) as f32 })
                    .accessibility_label(t("disk.used")),
                ),
            )
          }),
      )
      .child(div().text_xs().text_color(theme.muted_foreground).child(t("cleanup.scope")))
      .when(disk_report.is_some_and(|report| report.partial), |view| {
        view.child(div().text_xs().text_color(theme.muted_foreground).child(t("disk.index_partial")))
      })
      .when(model.disk.error.is_some(), |view| view.child(component::alert::Alert::error("cleanup-index-error", t("disk.error"))))
      .when(self.skipped > 0, |view| {
        view.child(div().text_xs().text_color(theme.muted_foreground).child(tf("cleanup.skipped", &[("count", &self.skipped.to_string())])))
      })
      .when_some(self.project_notice, |view, notice| view.child(div().text_sm().child(t(notice))))
      .when(self.loading, |view| view.child(div().text_sm().child(t("cleanup.loading"))))
      .when(!self.loading && self.rows.is_empty(), |view| view.child(div().text_sm().child(t("cleanup.empty"))));

    for (group, title, icon, color) in [
      (CleanupGroup::Build, "cleanup.build_group", Lucide::Hammer, super::components::orange()),
      (CleanupGroup::Download, "cleanup.download_group", Lucide::Package, theme.blue),
      (CleanupGroup::Environment, "cleanup.manual_group", Lucide::Folder, theme.muted_foreground),
      (CleanupGroup::Application, "cleanup.app_group", Lucide::AppWindow, green()),
    ] {
      let mut rows: Vec<_> = self
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| {
          CleanupGroup::of(row.candidate.kind) == group
            && self.filter.is_none_or(|recommended| row.candidate.kind.recommended() == recommended)
            && (query.is_empty()
              || t(category(row.candidate.kind)).to_lowercase().contains(&query)
              || row.candidate.path.to_string_lossy().to_lowercase().contains(&query))
        })
        .collect();
      if rows.is_empty() {
        continue;
      }
      shown += rows.len();
      shown_selected += rows.iter().filter(|(_, row)| row.selected && !row.moved).count();
      rows.sort_by(|(_, a), (_, b)| b.candidate.bytes.cmp(&a.candidate.bytes).then_with(|| a.candidate.path.cmp(&b.candidate.path)));
      let group_bytes = rows.iter().filter(|(_, row)| !row.moved).fold(0_u64, |total, (_, row)| total.saturating_add(row.candidate.bytes));
      let count = rows.len();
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
                  h_flex()
                    .size(px(32.))
                    .flex_none()
                    .justify_center()
                    .rounded(px(7.))
                    .bg(color.opacity(0.12))
                    .child(Icon::new(icon).size(px(16.)).text_color(color)),
                )
                .child(
                  v_flex()
                    .gap_1()
                    .min_w_0()
                    .flex_1()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(t(category(row.candidate.kind))))
                    .child(
                      div()
                        .id(SharedString::from(format!("cleanup-path-{index}")))
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(path_tip.clone())
                        .tooltip(move |window, cx| component::tooltip::Tooltip::new(path_tip.clone()).build(window, cx)),
                    ),
                )
                .child(Tag::secondary().child(if row.moved { t("cleanup.moved") } else { size(row.candidate.bytes) }))
                .child(
                  Button::new(SharedString::from(format!("cleanup-details-{index}")))
                    .ghost()
                    .small()
                    .icon(Lucide::Info)
                    .label(t("action.details"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                      this.inspected = (this.inspected != Some(index)).then_some(index);
                      cx.notify();
                    })),
                )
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
            .when(self.inspected == Some(index), |item| {
              item.child(
                v_flex()
                  .gap_2()
                  .p_3()
                  .rounded(px(8.))
                  .bg(theme.group_box)
                  .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(t("cleanup.when_cleaned")))
                  .child(div().text_xs().child(t(description)))
                  .child(
                    div()
                      .id(SharedString::from(format!("cleanup-detail-path-{index}")))
                      .overflow_x_scroll()
                      .child(super::components::mono(row.candidate.path.display().to_string()).text_xs().whitespace_nowrap()),
                  ),
              )
            })
            .when_some(row.error.as_ref(), |item, error| {
              item.child(div().pl(px(64.)).text_xs().text_color(theme.danger).child(tf("cleanup.item_error", &[("error", error)])))
            }),
        );
      }
      body = body.child(
        v_flex()
          .gap_2()
          .child(
            h_flex()
              .gap_2()
              .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(t(title)))
              .child(div().flex_1().text_xs().text_color(theme.muted_foreground).child(count.to_string()))
              .child(div().text_xs().text_color(theme.muted_foreground).child(size(group_bytes))),
          )
          .child(list),
      );
    }

    if shown == 0 && !self.loading && !self.rows.is_empty() {
      body = body.child(div().text_sm().text_color(theme.muted_foreground).child(t("catalog.no_match")));
    }
    v_flex().flex_1().min_h_0().w_full().child(scroll_region("cleanup-body", body, window, cx)).child(
      v_flex()
        .px_5()
        .py_3()
        .gap_2()
        .border_t_1()
        .border_color(theme.border)
        .when(selected > shown_selected, |view| {
          view.child(
            div()
              .text_xs()
              .text_color(theme.muted_foreground)
              .child(tf("cleanup.hidden_selection", &[("count", &(selected - shown_selected).to_string())])),
          )
        })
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
                .child(div().text_xs().text_color(theme.muted_foreground).child(t("cleanup.trash_note"))),
            )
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
