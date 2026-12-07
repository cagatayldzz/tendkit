use super::{
  components::{orange, selection_checkbox, status_tag, tool_icon},
  Workspace,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
  component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    scroll::{Scrollbar, ScrollbarMode},
    v_flex, ActiveTheme, Disableable, Icon, IconName, Sizable, Size,
  },
  *,
};
use std::collections::BTreeSet;
use tendkit_i18n::{t, tf};
use tendkit_model::{AppModel, ToolCategory, ToolRow, UpdateStatus};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum CatalogFilter {
  #[default]
  All,
  Installed,
  Updates,
  NotInstalled,
  Machine,
}

impl CatalogFilter {
  pub(super) fn includes(self, tool: &ToolRow, model: &AppModel) -> bool {
    match self {
      Self::All => true,
      Self::Machine => false,
      Self::Installed => {
        !tool.installations.is_empty()
          || match tool.id {
            "node" => model.tool("npm").is_some_and(|npm| !npm.installations.is_empty()),
            "rust" => !model.cargo_installations.is_empty(),
            _ => false,
          }
      }
      Self::Updates => model.can_update(tool),
      Self::NotInstalled => tool.scanned && !Self::Installed.includes(tool, model),
    }
  }
}

impl Workspace {
  pub(super) fn render_catalog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let machine = self.catalog_filter == CatalogFilter::Machine;
    if machine {
      self.scan_machine_inventory(false, cx);
    }

    let model = self.model.read(cx);
    let catalog = model.tools.iter().filter(|tool| tool.id != "npm");
    let total = catalog.clone().count();
    let installed = catalog.clone().filter(|tool| CatalogFilter::Installed.includes(tool, model)).count();
    let not_installed = catalog.filter(|tool| CatalogFilter::NotInstalled.includes(tool, model)).count();
    let updates = model.update_count();
    let updatable = model.updatable_ids().len();
    let checking = model.is_checking_updates();
    let busy = model.busy();
    let scanning = model.is_scanning;
    let last_check = model.last_update_check.map(crate::platform::local_time);
    let show_bar = !model.selected.is_empty() || model.is_planning;
    let error = model.error.clone();
    let tools = self.visible_tools(cx);
    let manageable: Vec<_> = tools.iter().filter(|tool| model.can_manage(tool)).map(|tool| tool.id).collect();
    let all_selected = !manageable.is_empty() && manageable.iter().all(|id| model.selected.contains(*id));
    let can_select = !manageable.is_empty() && !busy;

    let mut filters = h_flex().gap_2().flex_wrap();
    for (filter, label, count) in [
      (CatalogFilter::All, "filter.all", total),
      (CatalogFilter::Installed, "nav.installed", installed),
      (CatalogFilter::Updates, "nav.updates", updates),
      (CatalogFilter::NotInstalled, "status.not_installed", not_installed),
    ] {
      let active = self.catalog_filter == filter;
      filters = filters.child(
        Button::new(SharedString::from(format!("catalog-filter-{label}")))
          .ghost()
          .small()
          .label(format!("{}  {count}", t(label)))
          .when(active, |button| button.bg(theme.tab_active).text_color(theme.tab_active_foreground))
          .on_click(cx.listener(move |this, _, _, cx| {
            this.catalog_filter = filter;
            this.focused_tool = None;
            cx.notify();
          })),
      );
    }

    filters = filters.child(
      Button::new("catalog-machine")
        .ghost()
        .small()
        .label(t("inventory.filter"))
        .when(machine, |button| button.bg(theme.tab_active).text_color(theme.tab_active_foreground))
        .on_click(cx.listener(|this, _, _, cx| {
          this.catalog_filter = CatalogFilter::Machine;
          this.focused_tool = None;
          cx.notify();
        })),
    );

    let header = v_flex()
      .w_full()
      .px_5()
      .py_4()
      .gap_3()
      .border_b_1()
      .border_color(theme.border)
      .child(
        h_flex()
          .gap_3()
          .child(v_flex().gap_1().flex_1().min_w_0().child(div().text_size(px(23.)).font_weight(FontWeight::SEMIBOLD).child(t("nav.tools"))).child(
            div().text_xs().text_color(theme.muted_foreground).child(if machine {
              t("inventory.subtitle")
            } else if scanning {
              t("activity.scanning")
            } else if checking {
              t("catalog.checking")
            } else if let Some(time) = last_check {
              tf("catalog.checked_at", &[("time", &time)])
            } else {
              t("catalog.not_checked")
            }),
          ))
          .child(if machine {
            Button::new("inventory-refresh")
              .outline()
              .small()
              .icon(IconName::RefreshCw)
              .label(t("inventory.refresh"))
              .disabled(self.machine_inventory.loading)
              .on_click(cx.listener(|this, _, _, cx| this.scan_machine_inventory(true, cx)))
          } else {
            Button::new("check-updates")
              .outline()
              .small()
              .icon(IconName::RefreshCw)
              .label(t("action.check_updates"))
              .disabled(busy || checking)
              .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |model, cx| model.check_all_latest(true, cx));
              }))
          })
          .when(!machine && updatable > 0, |this| {
            this.child(
              Button::new("update-all")
                .primary()
                .small()
                .icon(IconName::ArrowUp)
                .label(tf("action.update_all_count", &[("count", &updatable.to_string())]))
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| {
                  this.model.update(cx, |model, cx| model.update_all(cx));
                })),
            )
          }),
      )
      .child(h_flex().w_full().gap_2().flex_wrap().child(filters).child(div().flex_1()).child(
        div().w(px(220.)).child(Input::new(&self.search).with_size(Size::Medium).prefix(Icon::new(IconName::Search).small()).cleanable(true)),
      ));

    if machine {
      return v_flex()
        .size_full()
        .child(header)
        .child(catalog_scroll("machine-inventory", self.render_machine_inventory(cx), window, cx))
        .into_any_element();
    }

    let mut body = v_flex().w_full().max_w(px(1200.)).p_5().gap_4().child(
      h_flex()
        .gap_2()
        .child(div().flex_1().text_sm().text_color(theme.muted_foreground).child(tf("catalog.visible_count", &[("count", &tools.len().to_string())])))
        .when(!manageable.is_empty(), |row| {
          row.child(
            Button::new("catalog-select-visible")
              .ghost()
              .small()
              .label(t(if all_selected { "catalog.deselect_visible" } else { "catalog.select_visible" }))
              .disabled(!can_select)
              .on_click(cx.listener(move |this, _, _, cx| {
                this.model.update(cx, |model, cx| {
                  if !model.busy() {
                    for id in &manageable {
                      model.toggle_selected(id, !all_selected, cx);
                    }
                  }
                });
              })),
          )
        }),
    );

    if !cfg!(target_os = "macos") {
      body = body.child(Alert::info("platform-preview", t("platform.preview")));
    }
    if let Some(error) = error {
      body = body.child(Alert::error("catalog-error", error));
    }
    if tools.is_empty() {
      body = body.child(
        v_flex()
          .items_center()
          .gap_3()
          .py(px(60.))
          .text_color(theme.muted_foreground)
          .child(Icon::new(IconName::Search).size(px(28.)))
          .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(t("catalog.no_match")))
          .child(div().text_size(px(12.)).child(t("catalog.no_match_hint"))),
      );
    }

    for category in ToolCategory::ALL {
      let mut members: Vec<_> = tools.iter().filter(|tool| tool.category() == category).collect();
      if members.is_empty() {
        continue;
      }
      members.sort_by_key(|tool| !self.model.read(cx).can_update(tool));
      let mut rows = v_flex().rounded(px(10.)).border_1().border_color(theme.border).bg(theme.background).overflow_hidden();
      for (index, tool) in members.iter().enumerate() {
        if index > 0 {
          rows = rows.child(div().h_px().bg(theme.border.opacity(0.5)));
        }
        rows = rows.child(self.catalog_row(tool, cx));
      }
      body = body.child(
        v_flex()
          .gap_3()
          .child(
            h_flex()
              .gap_2()
              .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(category.title()))
              .child(div().text_size(px(11.)).text_color(theme.muted_foreground).child(format!("{}", members.len()))),
          )
          .child(rows),
      );
    }

    let focused = self.focused_tool.and_then(|id| self.model.read(cx).tool(id)).cloned();
    v_flex()
      .size_full()
      .child(header)
      .child(
        h_flex()
          .flex_1()
          .min_h_0()
          .items_stretch()
          .child(catalog_scroll("tool-catalog", h_flex().w_full().justify_center().child(body), window, cx))
          .when_some(focused.as_ref(), |view, tool| view.child(self.render_detail(tool, window, cx))),
      )
      .when(show_bar, |this| this.child(self.installation_bar(cx)))
      .into_any_element()
  }

  fn catalog_row(&self, tool: &ToolRow, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let id = tool.id;
    let selected = self.model.read(cx).selected.contains(id);
    let model = self.model.read(cx);
    let tag = status_tag(model, tool);
    let focused = self.focused_tool == Some(id);
    let companion = match id {
      "node" => Some(("npm", model.tool("npm").and_then(ToolRow::installed_version))),
      "rust" => Some(("Cargo", model.cargo_installations.first().and_then(|installation| installation.version.as_deref()))),
      _ => None,
    };
    let name = catalog_name(tool);
    let version = match model.update_status(tool) {
      Some(UpdateStatus::Available { installed, latest }) => format!("v{installed} → v{latest}"),
      _ => tool.installed_version().map(|version| format!("v{version}")).unwrap_or_default(),
    };
    let has_update = model.can_update(tool);
    let can_update = has_update && !model.busy();
    let hover_background = theme.list_hover;

    h_flex()
      .id(SharedString::from(format!("catalog-{id}")))
      .w_full()
      .min_w_0()
      .gap_3()
      .px_3()
      .py_2()
      .bg(if selected || focused { theme.list_active } else { theme.background })
      .when(!selected && !focused, |row| row.hover(move |style| style.bg(hover_background)))
      .when(tool.is_system_python(), |row| row.child(div().w(px(14.)).flex_none()))
      .when(!tool.is_system_python(), |row| row.child(selection_checkbox(&self.model, tool, false, cx)))
      .child(tool_icon(tool, 32., cx))
      .child(
        v_flex()
          .flex_1()
          .min_w_0()
          .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(name))
          .child(div().text_xs().text_color(theme.muted_foreground).truncate().child(tool.subtitle())),
      )
      .child(
        v_flex()
          .gap_1()
          .items_end()
          .min_w(px(120.))
          .child(tag)
          .child(div().text_xs().text_color(if has_update { orange() } else { theme.muted_foreground }).child(version))
          .when_some(companion, |column, (name, version)| {
            column.child(div().text_xs().text_color(theme.muted_foreground).child(format!("{name} {}", version.unwrap_or("—"))))
          }),
      )
      .child(
        h_flex()
          .gap_2()
          .flex_none()
          .when(can_update, |row| {
            let update_model = self.model.clone();
            row.child(
              Button::new(SharedString::from(format!("update-{id}")))
                .primary()
                .xsmall()
                .label(t("action.update"))
                .accessibility_label(tf("action.update_accessibility", &[("name", tool.name)]))
                .on_click(move |_, _, cx| update_model.update(cx, |model, cx| model.prepare(Some(BTreeSet::from([id.to_string()])), cx))),
            )
          })
          .child(
            Button::new(SharedString::from(format!("details-{id}")))
              .ghost()
              .small()
              .label(t("action.details"))
              .icon(IconName::ChevronRight)
              .accessibility_label(tf("action.details_accessibility", &[("name", name)]))
              .on_click(cx.listener(move |this, _, _, cx| {
                if this.focused_tool == Some(id) {
                  this.focused_tool = None;
                  cx.notify();
                } else {
                  this.focus_tool(id, cx);
                }
              })),
          ),
      )
  }
}

pub(super) fn catalog_name(tool: &ToolRow) -> &'static str {
  match tool.id {
    "node" => "Node.js + npm",
    "rust" => "Rust + Cargo",
    _ => tool.name,
  }
}

fn catalog_scroll(id: &'static str, content: impl IntoElement, window: &mut Window, cx: &mut App) -> impl IntoElement {
  let handle = window.use_keyed_state(id, cx, |_, _| ScrollHandle::default()).read(cx).clone();
  div()
    .relative()
    .flex_1()
    .min_w_0()
    .min_h_0()
    .child(div().id(id).size_full().overflow_y_scroll().track_scroll(&handle).child(content))
    .child(Scrollbar::vertical(&handle).mode(ScrollbarMode::Always))
}
