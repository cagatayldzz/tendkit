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
}

impl CatalogFilter {
  pub(super) fn includes(self, tool: &ToolRow, model: &AppModel) -> bool {
    match self {
      Self::All => true,
      Self::Installed => tool.installed_version().is_some(),
      Self::Updates => model.can_update(tool),
      Self::NotInstalled => tool.scanned && tool.installations.is_empty(),
    }
  }
}

impl Workspace {
  pub(super) fn render_catalog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    if self.focused_tool.is_some_and(|id| self.visible_tools(cx).iter().any(|tool| tool.id == id)) {
      return self.render_detail(window, cx).into_any_element();
    }

    let model = self.model.read(cx);
    let installed = model.installed_count();
    let total = model.tools.len();
    let not_installed = model.tools.iter().filter(|t| t.scanned && t.installations.is_empty()).count();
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
            cx.notify();
          })),
      );
    }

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
            div().text_xs().text_color(theme.muted_foreground).child(if scanning {
              t("activity.scanning")
            } else if checking {
              t("catalog.checking")
            } else if let Some(time) = last_check {
              tf("catalog.checked_at", &[("time", &time)])
            } else {
              t("catalog.not_checked")
            }),
          ))
          .child(
            Button::new("check-updates")
              .outline()
              .small()
              .icon(IconName::RefreshCw)
              .label(t("action.check_updates"))
              .disabled(busy || checking)
              .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |model, cx| model.check_all_latest(true, cx));
              })),
          )
          .when(updatable > 0, |this| {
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

    v_flex()
      .size_full()
      .child(header)
      .child(div().id("tool-catalog").flex_1().min_h_0().overflow_y_scroll().child(h_flex().w_full().justify_center().child(body)))
      .when(show_bar, |this| this.child(self.installation_bar(cx)))
      .into_any_element()
  }

  fn catalog_row(&self, tool: &ToolRow, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let id = tool.id;
    let selected = self.model.read(cx).selected.contains(id);
    let model = self.model.read(cx);
    let tag = status_tag(model, tool);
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
      .bg(if selected { theme.list_active } else { theme.background })
      .when(!selected, |row| row.hover(move |style| style.bg(hover_background)))
      .child(selection_checkbox(&self.model, tool, false, cx))
      .child(tool_icon(tool, 32., cx))
      .child(
        v_flex()
          .flex_1()
          .min_w_0()
          .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(tool.name))
          .child(div().text_xs().text_color(theme.muted_foreground).truncate().child(tool.subtitle())),
      )
      .child(
        v_flex()
          .gap_1()
          .items_end()
          .min_w(px(120.))
          .child(tag)
          .child(div().text_xs().text_color(if has_update { orange() } else { theme.muted_foreground }).child(version)),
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
              .accessibility_label(tf("action.details_accessibility", &[("name", tool.name)]))
              .on_click(cx.listener(move |this, _, _, cx| this.focus_tool(id, cx))),
          ),
      )
  }
}
