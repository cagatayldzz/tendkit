use super::{
  components::{orange, scroll_region, status_tag, tool_icon},
  Workspace,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
  component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    h_flex, v_flex, ActiveTheme, Disableable, IconName, Sizable,
  },
  *,
};
use std::collections::BTreeSet;
use tendkit_i18n::{t, tf};
use tendkit_model::{ToolRow, UpdateStatus};

impl Workspace {
  pub(super) fn render_catalog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    self.load_packages(cx);

    let model = self.model.read(cx);
    let updatable = model.updatable_ids().len();
    let checking = model.is_checking_updates();
    let busy = model.busy();
    let planning = model.is_planning;
    let status = if model.is_scanning {
      t("activity.scanning")
    } else if planning {
      t("activity.planning")
    } else if checking {
      t("catalog.checking")
    } else if let Some(time) = model.last_update_check.map(crate::platform::local_time) {
      tf("catalog.checked_at", &[("time", &time)])
    } else {
      t("catalog.not_checked")
    };
    let error = model.error.clone();
    let tools = self.visible_tools(cx);

    let header = h_flex()
      .gap_2()
      .child(
        v_flex()
          .flex_1()
          .min_w_0()
          .child(div().text_size(px(21.)).font_weight(FontWeight::SEMIBOLD).child(t("nav.tools")))
          .child(div().text_xs().text_color(theme.muted_foreground).child(status)),
      )
      .child(Button::new("check-updates").ghost().icon(IconName::RefreshCw).label(t("action.check_updates")).disabled(busy || checking).on_click(
        cx.listener(|this, _, _, cx| {
          this.model.update(cx, |model, cx| model.check_all_latest(true, cx));
        }),
      ))
      .when(updatable > 0, |header| {
        header.child(
          Button::new("update-all")
            .primary()
            .icon(IconName::ArrowUp)
            .label(tf("action.update_all_count", &[("count", &updatable.to_string())]))
            .disabled(busy)
            .on_click(cx.listener(|this, _, _, cx| {
              this.model.update(cx, |model, cx| model.update_all(cx));
            })),
        )
      });

    let mut body = v_flex().w_full().max_w(px(900.)).p_5().gap_4().child(header);
    if !cfg!(target_os = "macos") {
      body = body.child(Alert::info("platform-preview", t("platform.preview")));
    }
    if let Some(error) = error {
      body = body.child(Alert::error("catalog-error", error));
    }

    let mut rows = v_flex().rounded(px(10.)).border_1().border_color(theme.border).overflow_hidden();
    for (index, tool) in tools.iter().enumerate() {
      if index > 0 {
        rows = rows.child(div().h_px().bg(theme.border.opacity(0.5)));
      }
      rows = rows.child(self.catalog_row(tool, cx));
    }
    body = body.child(rows);

    let focused = self.focused_tool.and_then(|id| self.model.read(cx).tool(id)).cloned();
    h_flex()
      .size_full()
      .items_stretch()
      .child(scroll_region("tool-catalog", h_flex().w_full().justify_center().child(body), window, cx))
      .when_some(focused.as_ref(), |view, tool| view.child(self.render_detail(tool, window, cx)))
      .into_any_element()
  }

  fn catalog_row(&self, tool: &ToolRow, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let id = tool.id;
    let model = self.model.read(cx);
    let focused = self.focused_tool == Some(id);
    let name = catalog_name(tool);
    let installed = tool.installed_version();
    let version = match model.update_status(tool) {
      Some(UpdateStatus::Available { installed, latest }) => format!("v{installed} → v{latest}"),
      _ => installed.map(|version| format!("v{version}")).unwrap_or_default(),
    };
    let has_update = model.can_update(tool);
    let installable = tool.scanned && tool.installations.is_empty() && model.can_manage(tool);
    let action = if has_update { Some("action.update") } else { installable.then_some("action.install") };
    let busy = model.busy();
    // A button or version already says enough; tag only what neither explains.
    let tag = (action.is_none() && installed.is_none()).then(|| status_tag(model, tool));
    let toggle = cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
      if this.focused_tool == Some(id) {
        this.focused_tool = None;
        cx.notify();
      } else {
        this.focus_tool(id, cx);
      }
    });

    h_flex()
      .w_full()
      .min_w_0()
      .gap_3()
      .px_3()
      .py_2()
      .bg(if focused { theme.list_active } else { theme.background })
      .child(
        h_flex()
          .id(SharedString::from(format!("catalog-{id}")))
          .flex_1()
          .min_w_0()
          .gap_3()
          .cursor_pointer()
          .on_click(toggle)
          .child(tool_icon(tool, 32., cx))
          .child(div().flex_1().min_w_0().truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(name))
          .child(div().text_xs().text_color(if has_update { orange() } else { theme.muted_foreground }).child(version))
          .children(tag),
      )
      .when_some(action, |row, label| {
        let prepare_model = self.model.clone();
        row.child(
          Button::new(SharedString::from(format!("prepare-{id}")))
            .primary()
            .small()
            .label(t(label))
            .disabled(busy)
            .accessibility_label(format!("{} {name}", t(label)))
            .on_click(move |_, _, cx| prepare_model.update(cx, |model, cx| model.prepare(Some(BTreeSet::from([id.to_string()])), cx))),
        )
      })
      .child(
        Button::new(SharedString::from(format!("details-{id}")))
          .ghost()
          .small()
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
