use super::{components::green, disk::size};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
  component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    h_flex,
    progress::Progress,
    tag::Tag,
    v_flex, ActiveTheme, Disableable, Icon, Sizable,
  },
  *,
};
use gpui_kit_assets::IconName as Lucide;
use tendkit_i18n::{t, tf};
use tendkit_model::AppModel;
use tendkit_storage::cleanup::{self, CleanupCandidate, CleanupKind};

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
  busy: bool,
  completed: bool,
  error: Option<String>,
  skipped: usize,
  project_notice: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CleanupGroup {
  Build,
  Download,
  Environment,
}

impl CleanupGroup {
  fn of(kind: CleanupKind) -> Self {
    match kind {
      CleanupKind::RustTarget | CleanupKind::XcodeDerivedData => Self::Build,
      CleanupKind::NodeModules | CleanupKind::PythonEnvironment => Self::Environment,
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
    Self { model, rows: Vec::new(), loading: true, busy: false, completed: false, error: None, skipped: 0, project_notice: None }
  }

  pub(super) fn is_busy(&self) -> bool {
    self.busy || self.loading
  }

  fn choose_project(&mut self, cx: &mut Context<Self>) {
    if self.loading || self.busy {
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
              this.skipped += skipped;
              let mut added = 0;
              for candidate in candidates {
                if !this
                  .rows
                  .iter()
                  .filter(|row| !row.moved)
                  .any(|row| candidate.path.starts_with(&row.candidate.path) || row.candidate.path.starts_with(&candidate.path))
                {
                  this.rows.push(CleanupRow { candidate, selected: false, moved: false, error: None });
                  added += 1;
                }
              }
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

  fn move_selected(&mut self, cx: &mut Context<Self>) {
    if self.is_busy() || self.model.read(cx).busy() || self.model.read(cx).disk.scanning {
      return;
    }
    let selected: Vec<_> =
      self.rows.iter().enumerate().filter(|(_, row)| row.selected && !row.moved).map(|(index, row)| (index, row.candidate.clone())).collect();
    if selected.is_empty() {
      return;
    }
    self.busy = true;
    self.error = None;
    let task = cx.background_executor().spawn(async move {
      cleanup::invalidate_cache()?;
      let home = tendkit_storage::paths::home_dir();
      let results: Vec<_> = selected
        .into_iter()
        .map(|(index, candidate)| {
          let result = cleanup::move_to_trash(&candidate, &home, crate::platform::trash_directory);
          (index, result)
        })
        .collect();
      Ok::<_, String>(results)
    });
    cx.spawn(async move |this, cx| {
      let result = task.await;
      let _ = this.update(cx, |this, cx| {
        this.busy = false;
        match result {
          Ok(results) => {
            for (index, result) in results {
              let row = &mut this.rows[index];
              match result {
                Ok(()) => {
                  row.moved = true;
                  row.selected = false;
                  row.error = None;
                }
                Err(error) => row.error = Some(error),
              }
            }
            this.completed = true;
            this.model.update(cx, |model, cx| model.invalidate_disk_index(cx));
          }
          Err(error) => this.error = Some(error),
        }
        cx.notify();
      });
    })
    .detach();
    cx.notify();
  }
}

impl Render for DiskCleanup {
  fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let model = self.model.read(cx);
    let locked = self.is_busy() || model.busy() || model.disk.scanning;
    let disk_report = model.disk.index.as_ref().and_then(|index| index.report(&index.root));
    let capacity = disk_report.and_then(|report| report.capacity);
    let available = self.rows.iter().filter(|row| !row.moved).fold(0_u64, |total, row| total.saturating_add(row.candidate.bytes));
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
          .child(v_flex().flex_1().min_w_0().gap_1().child(div().text_xs().text_color(theme.muted_foreground).child(t("cleanup.available"))).child(
            div().text_size(px(26.)).font_weight(FontWeight::SEMIBOLD).text_color(green()).child(if self.loading && self.rows.is_empty() {
              "—".into()
            } else {
              size(available)
            }),
          ))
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
      .child(
        h_flex()
          .gap_2()
          .child(Button::new("cleanup-recommended").outline().small().label(t("cleanup.recommended")).disabled(locked).on_click(cx.listener(
            |this, _, _, cx| {
              for row in &mut this.rows {
                row.selected = !row.moved && row.candidate.kind.recommended();
              }
              cx.notify();
            },
          )))
          .child(Button::new("cleanup-clear").ghost().small().label(t("cleanup.clear")).disabled(locked || selected == 0).on_click(cx.listener(
            |this, _, _, cx| {
              for row in &mut this.rows {
                row.selected = false;
              }
              cx.notify();
            },
          )))
          .child(div().flex_1())
          .child(
            Button::new("cleanup-project")
              .outline()
              .small()
              .icon(Lucide::FolderPlus)
              .label(t("cleanup.choose_project"))
              .disabled(locked)
              .on_click(cx.listener(|this, _, _, cx| this.choose_project(cx))),
          ),
      )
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
    ] {
      let mut rows: Vec<_> = self.rows.iter().enumerate().filter(|(_, row)| CleanupGroup::of(row.candidate.kind) == group).collect();
      if rows.is_empty() {
        continue;
      }
      rows.sort_by(|(_, a), (_, b)| b.candidate.bytes.cmp(&a.candidate.bytes).then_with(|| a.candidate.path.cmp(&b.candidate.path)));
      let group_bytes = rows.iter().filter(|(_, row)| !row.moved).fold(0_u64, |total, (_, row)| total.saturating_add(row.candidate.bytes));
      let mut list = v_flex().rounded(px(10.)).border_1().border_color(theme.border);
      for (position, (index, row)) in rows.into_iter().enumerate() {
        let path = row.candidate.path.clone();
        let path_tip = path.to_string_lossy().into_owned();
        let description = match row.candidate.kind {
          CleanupKind::HomebrewCache | CleanupKind::XcodeDerivedData => "cleanup.manual_cache_effect",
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
            .child(div().pl(px(64.)).text_xs().text_color(theme.muted_foreground).child(t(description)))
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
              .child(div().flex_1().text_sm().font_weight(FontWeight::SEMIBOLD).child(t(title)))
              .child(div().text_xs().text_color(theme.muted_foreground).child(size(group_bytes))),
          )
          .child(list),
      );
    }

    v_flex().flex_1().min_h_0().w_full().child(div().id("cleanup-body").flex_1().min_h_0().overflow_y_scroll().child(body)).child(
      v_flex()
        .px_5()
        .py_3()
        .gap_2()
        .border_t_1()
        .border_color(theme.border)
        .when(self.completed, |view| {
          view.child(div().text_sm().child(tf("cleanup.result", &[("count", &self.rows.iter().filter(|row| row.moved).count().to_string())])))
        })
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
                .label(t(if self.busy { "cleanup.moving" } else { "cleanup.trash" }))
                .disabled(locked || selected == 0)
                .on_click(cx.listener(|this, _, _, cx| this.move_selected(cx))),
            ),
        ),
    )
  }
}
