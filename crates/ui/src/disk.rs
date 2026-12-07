use super::{
  components::{scroll_region, section_sidebar},
  Workspace,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
  component::{
    alert::Alert,
    breadcrumb::{Breadcrumb, BreadcrumbItem},
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    h_flex,
    input::Input,
    menu::{ContextMenuExt, PopupMenuItem},
    notification::Notification,
    progress::Progress,
    skeleton::Skeleton,
    tag::Tag,
    v_flex, ActiveTheme, Disableable, Icon, IconName, Sizable, WindowExt,
  },
  *,
};
use gpui_kit_assets::IconName as Lucide;
use std::path::PathBuf;
use tendkit_i18n::{t, tf};

pub(super) fn size(bytes: u64) -> String {
  let units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
  let mut value = bytes as f64;
  let mut unit = 0;
  while value >= 1024. && unit < units.len() - 1 {
    value /= 1024.;
    unit += 1;
  }
  format!("{value:.1} {}", units[unit])
}

impl Workspace {
  fn browse_disk(&mut self, path: PathBuf, cx: &mut Context<Self>) {
    self.disk_visible = 100;
    self.model.update(cx, |model, cx| model.browse_disk(path, cx));
  }

  pub(super) fn render_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let scanning = self.model.read(cx).disk.scanning;
    let cleanup_busy = self.disk_cleanup.as_ref().is_some_and(|cleanup| cleanup.read(cx).is_busy());
    let cleanup_supported = cfg!(any(target_os = "macos", target_os = "linux"));
    if cleanup_supported && !scanning && self.disk_cleanup.is_none() && !self.disk_browsing {
      let model = self.model.clone();
      let proposals = model.read(cx).disk.index.as_ref().map(|index| index.cleanup_proposals()).unwrap_or_default();
      let cleanup = cx.new(|cx| super::disk_cleanup::DiskCleanup::new(proposals, model, window, cx));
      cx.observe(&cleanup, |_, _, cx| cx.notify()).detach();
      self.disk_cleanup = Some(cleanup);
    }

    let sidebar = section_sidebar(cx)
      .child(div().px_1().text_size(px(21.)).font_weight(FontWeight::SEMIBOLD).child(t("disk.title")))
      .when(cleanup_supported, |header| {
        header.child(
          v_flex()
            .gap_1()
            .child(
              Button::new("disk-cleanup-view")
                .ghost()
                .w_full()
                .accessibility_label(t("cleanup.open"))
                .child(h_flex().flex_1().gap_2().child(Icon::new(Lucide::Trash).size(px(15.))).child(t("cleanup.open")))
                .when(!self.disk_browsing, |button| button.bg(theme.tab_active).text_color(theme.tab_active_foreground))
                .on_click(cx.listener(|this, _, _, cx| {
                  this.disk_browsing = false;
                  cx.notify();
                })),
            )
            .child(
              Button::new("disk-browse-view")
                .ghost()
                .w_full()
                .accessibility_label(t("disk.browse"))
                .child(h_flex().flex_1().gap_2().child(Icon::new(Lucide::Folder).size(px(15.))).child(t("disk.browse")))
                .when(self.disk_browsing, |button| button.bg(theme.tab_active).text_color(theme.tab_active_foreground))
                .on_click(cx.listener(|this, _, _, cx| {
                  this.disk_browsing = true;
                  cx.notify();
                })),
            ),
        )
      })
      .child(if scanning {
        Button::new("disk-stop").outline().w_full().label(t("disk.stop")).on_click(cx.listener(|this, _, _, cx| this.model.read(cx).cancel_disk()))
      } else {
        Button::new("disk-refresh").outline().w_full().icon(IconName::RefreshCw).label(t("disk.refresh")).disabled(cleanup_busy).on_click(
          cx.listener(|this, _, _, cx| {
            if this.disk_cleanup.as_ref().is_some_and(|cleanup| cleanup.read(cx).is_busy()) {
              return;
            }
            this.disk_cleanup = None;
            this.model.update(cx, |model, cx| model.refresh_disk_index(cx));
          }),
        )
      });

    let controls = if self.disk_browsing {
      Some(self.disk_browser_controls(cx).into_any_element())
    } else {
      self.disk_cleanup.as_ref().map(|cleanup| cleanup.update(cx, |view, cx| view.render_controls(cx).into_any_element()))
    };
    let content = if self.disk_browsing {
      self.render_disk_browser(window, cx).into_any_element()
    } else if let Some(cleanup) = &self.disk_cleanup {
      cleanup.clone().into_any_element()
    } else {
      v_flex()
        .p_5()
        .gap_3()
        .child(div().text_sm().child(t("disk.scanning")))
        .child(Progress::new("cleanup-disk-progress").small().loading(true).accessibility_label(t("disk.scanning")))
        .into_any_element()
    };

    h_flex()
      .size_full()
      .min_w_0()
      .items_stretch()
      .child(sidebar.when_some(controls, |sidebar, controls| sidebar.child(div().h_px().bg(theme.border)).child(controls)))
      .child(v_flex().flex_1().min_w_0().min_h_0().child(content))
  }

  fn disk_browser_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
    let sort_key = if self.disk_sort_name { "disk.sort_name" } else { "disk.sort_size" };
    v_flex()
      .gap_2()
      .child(Input::new(&self.disk_search).with_size(component::Size::Medium).prefix(Icon::new(IconName::Search).small()).cleanable(true))
      .child(
        Button::new("disk-sort")
          .ghost()
          .w_full()
          .justify_start()
          .icon(if self.disk_sort_name { Lucide::ArrowDownAZ } else { Lucide::ArrowDownWideNarrow })
          .label(t(sort_key))
          .on_click(cx.listener(|this, _, _, cx| {
            this.disk_sort_name = !this.disk_sort_name;
            this.disk_visible = 100;
            cx.notify();
          })),
      )
      .child(div().px_2().child(Checkbox::new("disk-hidden").small().checked(self.disk_show_hidden).label(t("disk.show_hidden")).on_click(
        cx.listener(|this, checked, _, cx| {
          this.disk_show_hidden = *checked;
          this.disk_visible = 100;
          cx.notify();
        }),
      )))
  }

  fn render_disk_browser(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let disk = &self.model.read(cx).disk;
    let theme = cx.theme().clone();
    let scanning = disk.scanning;
    let current = disk.path.clone();
    let parent = current.parent().map(|path| path.to_path_buf());
    let home = tendkit_storage::paths::home_dir();
    let capacity = disk.index.as_ref().and_then(|index| index.report(&index.root)).and_then(|report| report.capacity);
    let mut summary = h_flex().w_full().gap_4().flex_wrap();
    for (label, value) in [("disk.total", capacity.map(|v| v.0)), ("disk.used", capacity.map(|v| v.1)), ("disk.free", capacity.map(|v| v.2))] {
      summary = summary.child(
        h_flex()
          .gap_2()
          .child(div().text_xs().text_color(theme.muted_foreground).child(t(label)))
          .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(value.map(size).unwrap_or_else(|| "—".into()))),
      );
    }
    let mut header = v_flex().w_full().gap_2().px_5().py_3().border_b_1().border_color(theme.border).child(summary);
    let mut crumbs = Breadcrumb::new();
    let mut ancestors: Vec<_> = current.ancestors().take(4).map(|path| path.to_path_buf()).collect();
    ancestors.reverse();
    for path in ancestors {
      let label = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| t("disk.root"));
      crumbs = crumbs.child(BreadcrumbItem::new(label).on_click(cx.listener(move |this, _, _, cx| this.browse_disk(path.clone(), cx))));
    }
    header = header.child(
      h_flex()
        .w_full()
        .gap_2()
        .child(
          Button::new("disk-home")
            .ghost()
            .small()
            .icon(Lucide::House)
            .tooltip(t("disk.home"))
            .on_click(cx.listener(move |this, _, _, cx| this.browse_disk(home.clone(), cx))),
        )
        .child(Button::new("disk-up").ghost().small().icon(IconName::ArrowUp).tooltip(t("disk.up")).disabled(parent.is_none()).on_click(cx.listener(
          move |this, _, _, cx| {
            if let Some(path) = &parent {
              this.browse_disk(path.clone(), cx);
            }
          },
        )))
        .child(div().flex_1().min_w_0().overflow_hidden().child(crumbs)),
    );
    if disk.developer_usage.counts.iter().any(|count| *count > 0) {
      let mut categories = h_flex().gap_2().flex_wrap();
      for (kind, key) in ["disk.developer_node", "disk.developer_rust", "disk.developer_python"].iter().enumerate() {
        if disk.developer_usage.counts[kind] > 0 {
          categories = categories.child(Tag::secondary().small().child(tf(
            "disk.developer_usage",
            &[("name", &t(key)), ("size", &size(disk.developer_usage.bytes[kind])), ("count", &disk.developer_usage.counts[kind].to_string())],
          )));
        }
      }
      header = header.child(
        v_flex()
          .gap_2()
          .child(div().text_sm().child(t("disk.developer_title")))
          .child(categories)
          .child(div().text_xs().text_color(theme.muted_foreground).child(t("disk.developer_scope"))),
      );
    }
    header = header.when(scanning, |header| header.child(div().text_xs().text_color(theme.muted_foreground).child(t("disk.scanning"))));
    let mut list = v_flex().w_full().gap_0();
    if scanning && disk.report.is_none() {
      list = list.child(v_flex().p_5().gap_3().child(div().text_sm().child(t("disk.scanning"))).children((0..5).map(|_| Skeleton::new().h(px(42.)))));
    }
    if disk.error.is_some() {
      list = list.child(div().p_4().child(Alert::error("disk-error", t("disk.error"))));
    }
    if let Some(index) = &disk.index {
      list = list.child(div().px_5().pt_2().text_xs().text_color(theme.muted_foreground).child(tf(
        "disk.index_date",
        &[("time", &crate::platform::local_date_time(std::time::UNIX_EPOCH + std::time::Duration::from_secs(index.scanned_at)))],
      )));
    }
    if disk.cache_error {
      list = list.child(div().px_5().py_2().text_xs().child(t("disk.cache_error")));
    }
    if !scanning && disk.index.is_none() && disk.error.is_none() {
      list = list.child(div().p_5().text_sm().child(t("cleanup.rescan")));
    }
    if !scanning && disk.index.is_some() && disk.report.is_none() {
      list = list.child(div().p_5().text_sm().child(t("disk.not_indexed")));
    }
    if let Some(report) = &disk.report {
      let total = report.entries.iter().map(|entry| entry.bytes).fold(0, u64::saturating_add);
      let query = self.disk_search.read(cx).value().trim().to_lowercase();
      let mut entries: Vec<_> = report
        .entries
        .iter()
        .filter(|entry| {
          let name = entry.path.file_name().unwrap_or_default().to_string_lossy();
          (self.disk_show_hidden || !name.starts_with('.')) && name.to_lowercase().contains(&query)
        })
        .collect();
      if self.disk_sort_name {
        entries.sort_by_key(|entry| entry.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase());
      }
      list = list.child(
        h_flex()
          .w_full()
          .px_5()
          .py_3()
          .gap_2()
          .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(tf("disk.items", &[("count", &entries.len().to_string())])))
          .child(div().flex_1())
          .child(Tag::secondary().small().child(tf("disk.measured", &[("size", &size(total))]))),
      );
      if report.partial || report.skipped > 0 {
        list = list.child(div().px_5().pb_2().text_xs().text_color(theme.muted_foreground).child(t("disk.index_partial")));
      }
      if !report.skipped_paths.is_empty() {
        let shown = self.disk_show_skipped;
        let mut skipped = v_flex().px_5().pb_2().gap_1().child(
          div()
            .id("disk-skipped-toggle")
            .cursor_pointer()
            .text_xs()
            .text_color(theme.blue)
            .child(if shown { t("disk.skipped_hide") } else { tf("disk.skipped_show", &[("count", &report.skipped.to_string())]) })
            .on_click(cx.listener(|this, _, _, cx| {
              this.disk_show_skipped = !this.disk_show_skipped;
              cx.notify();
            })),
        );
        if shown {
          for path in &report.skipped_paths {
            skipped =
              skipped.child(div().text_xs().font_family("Menlo").text_color(theme.muted_foreground).truncate().child(path.display().to_string()));
          }
          if report.skipped > report.skipped_paths.len() {
            skipped = skipped.child(
              div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(tf("disk.skipped_more", &[("count", &(report.skipped - report.skipped_paths.len()).to_string())])),
            );
          }
        }
        list = list.child(skipped);
      }
      if report.excluded > 0 {
        list = list.child(
          div()
            .px_5()
            .pb_3()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(tf("disk.excluded_count", &[("count", &report.excluded.to_string())])),
        );
      }
      list = list.child(
        h_flex()
          .px_5()
          .py_2()
          .gap_3()
          .bg(theme.foreground.opacity(0.025))
          .text_xs()
          .text_color(theme.muted_foreground)
          .child(div().flex_1().child(t("disk.name")))
          .child(div().w(px(140.)).child(t("disk.share")))
          .child(div().w(px(105.)).text_right().child(t("disk.size"))),
      );
      for (index, entry) in entries.iter().take(self.disk_visible).enumerate() {
        let path = entry.path.clone();
        let menu_path = path.clone();
        let terminal_path = if entry.directory { path.clone() } else { path.parent().unwrap_or(&path).to_path_buf() };
        let developer_kind = disk.index.as_ref().and_then(|index| index.developer_kind(entry));
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let fraction = if total > 0 { entry.bytes as f32 / total as f32 * 100. } else { 0. };
        let clickable = entry.directory && !entry.excluded;
        list = list.child(
          h_flex()
            .id(SharedString::from(format!("disk-row-{index}")))
            .w_full()
            .min_h(px(58.))
            .px_5()
            .py_2()
            .gap_3()
            .border_b_1()
            .border_color(theme.border.opacity(0.5))
            .when(clickable, |row| {
              row
                .cursor_pointer()
                .hover(|style| style.bg(theme.blue.opacity(0.06)))
                .on_click(cx.listener(move |this, _, _, cx| this.browse_disk(path.clone(), cx)))
            })
            .child(
              Icon::new(if entry.excluded || !entry.measured {
                Lucide::ShieldCheck
              } else if entry.directory {
                Lucide::Folder
              } else {
                Lucide::File
              })
              .size(px(20.))
              .text_color(if entry.directory { theme.blue } else { theme.muted_foreground }),
            )
            .child(v_flex().flex_1().min_w_0().gap_1().child(div().text_sm().font_weight(FontWeight::MEDIUM).truncate().child(name)).when(
              entry.excluded || !entry.measured,
              |column| {
                column.child(div().text_xs().text_color(theme.muted_foreground).child(t(if entry.excluded {
                  "disk.excluded"
                } else {
                  "disk.unmeasured"
                })))
              },
            ))
            .when_some(developer_kind, |row, kind| {
              row.child(Tag::secondary().small().child(t(["disk.developer_node", "disk.developer_rust", "disk.developer_python"][kind])))
            })
            .child(
              v_flex()
                .w(px(140.))
                .gap_1()
                .child(div().text_xs().text_color(theme.muted_foreground).child(if entry.excluded || !entry.measured {
                  "—".into()
                } else {
                  format!("{fraction:.1}%")
                }))
                .child(Progress::new(SharedString::from(format!("disk-share-{index}"))).small().value(fraction).accessibility_label(t("disk.share"))),
            )
            .child(div().w(px(105.)).text_right().text_sm().child(if entry.excluded || !entry.measured { "—".into() } else { size(entry.bytes) }))
            .context_menu(move |menu, _, _| {
              let reveal_path = menu_path.clone();
              let copy_path = menu_path.clone();
              let terminal_path = terminal_path.clone();
              menu
                .item(
                  PopupMenuItem::new(t(if cfg!(target_os = "macos") { "disk.reveal" } else { "disk.reveal_other" }))
                    .icon(Lucide::Folder)
                    .on_click(move |_, _, cx| cx.reveal_path(&reveal_path)),
                )
                .item(PopupMenuItem::new(t("disk.copy_path")).icon(Lucide::Copy).on_click(move |_, _, cx| {
                  cx.write_to_clipboard(ClipboardItem::new_string(copy_path.to_string_lossy().into_owned()));
                }))
                .item(PopupMenuItem::new(t("disk.terminal")).icon(Lucide::Terminal).disabled(!cfg!(target_os = "macos")).on_click(
                  move |_, window, cx| {
                    if let Err(error) = crate::platform::open_terminal(&terminal_path) {
                      window.push_notification(Notification::error(tf("disk.action_error", &[("error", &error.to_string())])), cx);
                    }
                  },
                ))
            }),
        );
      }
      if entries.len() > self.disk_visible {
        list =
          list.child(div().p_3().child(Button::new("disk-more").ghost().small().label(t("disk.more")).on_click(cx.listener(|this, _, _, cx| {
            this.disk_visible += 100;
            cx.notify();
          }))));
      }
      if entries.is_empty() {
        list = list.child(div().p_6().text_center().text_color(theme.muted_foreground).child(t("disk.empty")));
      }
    }
    scroll_region("disk-scroll", v_flex().w_full().min_w_0().child(header).child(list), window, cx)
  }
}
