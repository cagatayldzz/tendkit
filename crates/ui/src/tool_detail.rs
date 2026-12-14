use super::{
  catalog::catalog_name,
  components::{caption, card, mono, orange, selection_checkbox, status_tag, tool_icon},
  Workspace,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
  component::{
    button::{Button, ButtonVariants},
    h_flex,
    spinner::Spinner,
    tag::Tag,
    v_flex, ActiveTheme, Disableable, Icon, IconName, Sizable,
  },
  *,
};
use gpui_kit_assets::IconName as Lucide;
use std::collections::BTreeSet;
use tendkit_i18n::{t, tf};
use tendkit_model::{ToolRow, UpdateStatus};

impl Workspace {
  pub(super) fn render_detail(&self, tool: &ToolRow, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    v_flex()
      .w((window.viewport_size().width * 0.32).clamp(px(310.), px(420.)))
      .flex_none()
      .min_h_0()
      .border_l_1()
      .border_color(theme.border)
      .bg(theme.background)
      .child(
        h_flex()
          .px_4()
          .py_2()
          .border_b_1()
          .border_color(theme.border)
          .child(div().flex_1().text_sm().font_weight(FontWeight::SEMIBOLD).child(t("action.details")))
          .child(
            Button::new("close-tool-details")
              .ghost()
              .small()
              .icon(Lucide::X)
              .tooltip(t("detail.close_panel"))
              .accessibility_label(t("detail.close_panel"))
              .on_click(cx.listener(|this, _, _, cx| {
                this.focused_tool = None;
                cx.notify();
              })),
          ),
      )
      .child(div().id("detail").flex_1().min_h_0().overflow_y_scroll().child(div().p_4().child(self.tool_details(tool, cx))))
  }

  fn tool_details(&self, tool: &ToolRow, cx: &App) -> impl IntoElement {
    let theme = cx.theme().clone();
    let system_python = tool.is_system_python();
    let model = self.model.read(cx);
    let versions = h_flex()
      .w_full()
      .items_start()
      .flex_wrap()
      .gap_3()
      .child(detail_field(t("detail.current"), mono(tool.installed_version().unwrap_or("—").to_string()), cx))
      .when(!system_python, |row| row.child(detail_field(t("detail.latest"), self.latest_version(tool, cx), cx)));

    let locations = (!tool.installations.is_empty()).then(|| installation_locations(t("detail.locations"), &tool.installations, cx));
    let npm_details = model.tool("npm").filter(|_| tool.id == "node").map(|npm| {
      v_flex()
        .gap_3()
        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("npm"))
        .child(caption(t("detail.managed_with_node"), cx))
        .when(model.has_update(npm), |section| section.child(caption(t("detail.npm_note"), cx)))
        .child(
          h_flex()
            .w_full()
            .flex_wrap()
            .gap_2()
            .child(detail_field(t("detail.current"), mono(npm.installed_version().unwrap_or("—").to_string()), cx))
            .child(detail_field(t("detail.latest"), self.latest_version(npm, cx), cx)),
        )
        .children((!npm.installations.is_empty()).then(|| installation_locations(t("detail.locations"), &npm.installations, cx)))
    });
    let cargo_details = (tool.id == "rust").then(|| {
      let cargo = &model.cargo_installations;
      let version = cargo.first().and_then(|entry| entry.version.as_deref()).unwrap_or("—");
      v_flex()
        .gap_3()
        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("Cargo"))
        .child(detail_field(t("detail.current"), mono(version.to_string()), cx))
        .children((!cargo.is_empty()).then(|| installation_locations(t("detail.locations"), cargo, cx)))
    });

    let id = tool.id;
    let update_available = matches!(model.update_status(tool), Some(UpdateStatus::Available { .. }));
    let update_note = if update_available && !model.can_manage(tool) {
      let source = tool.primary().map(|installed| installed.source.as_str()).unwrap_or_default();
      Some(tf("detail.external_manager", &[("source", source)]))
    } else {
      None
    };
    let actions = (!system_python).then(|| {
      let label = match (id, tool.primary().is_some()) {
        ("homebrew", true) if !update_available => t("action.refresh"),
        (_, false) => t("action.install"),
        _ => t("action.update"),
      };
      let prepare_model = self.model.clone();
      let removal_model = self.model.clone();
      h_flex()
        .gap_2()
        .flex_wrap()
        .child(selection_checkbox(&self.model, tool, true, cx))
        .child(div().flex_1())
        .when(tool.removable, |this| {
          this.child(
            Button::new("remove-tool")
              .danger()
              .icon(Icon::new(Lucide::Trash))
              .label(t("action.remove"))
              .disabled(model.busy())
              .on_click(move |_, _, cx| removal_model.update(cx, |model, cx| model.prepare_removal(id, cx))),
          )
        })
        .child(
          Button::new("prepare")
            .primary()
            .label(label)
            .disabled(model.busy() || !model.can_manage(tool))
            .on_click(move |_, _, cx| prepare_model.update(cx, |model, cx| model.prepare(Some(BTreeSet::from([id.to_string()])), cx))),
        )
    });

    v_flex()
      .gap_5()
      .child(
        h_flex().gap_3().child(tool_icon(tool, 48., cx)).child(
          v_flex()
            .min_w_0()
            .gap_1()
            .child(
              h_flex()
                .gap_2()
                .flex_wrap()
                .child(div().text_size(px(24.)).font_weight(FontWeight::SEMIBOLD).child(catalog_name(tool)))
                .child(self.status(tool, cx)),
            )
            .child(div().text_size(px(13.)).text_color(theme.muted_foreground).child(tool.subtitle())),
        ),
      )
      .when_some(actions, |body, actions| {
        body.child(
          card(cx)
            .flex()
            .flex_col()
            .w_full()
            .p_4()
            .gap_3()
            .child(actions)
            .children(update_note.map(|note| caption(note, cx)))
            .when(tool.primary().is_some() && !tool.removable, |this| this.child(caption(t("detail.removal_unavailable"), cx))),
        )
      })
      .when(system_python, |body| body.child(card(cx).w_full().p_4().text_sm().child(t("detail.system_python_note"))))
      .child(versions)
      .children(locations)
      .children(npm_details)
      .children(cargo_details)
      .when(tool.primary().is_some(), |body| {
        body.child(
          v_flex().gap_2().child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(t("packages.title"))).child(self.package_list(tool, cx)),
        )
      })
  }

  fn status(&self, tool: &ToolRow, cx: &App) -> Div {
    let model = self.model.read(cx);
    // The version cards show the numbers, so the tag only names the state.
    let tag = match model.update_status(tool) {
      Some(UpdateStatus::Available { .. }) => Tag::warning().small().child(t("detail.update_available")),
      _ => status_tag(model, tool),
    };
    div().child(tag)
  }

  fn latest_version(&self, tool: &ToolRow, cx: &App) -> Div {
    let theme = cx.theme().clone();
    let model = self.model.read(cx);
    let id = tool.id;
    if model.checking_latest.contains(id) {
      h_flex().gap_2().child(Spinner::new().xsmall()).child(div().text_color(theme.muted_foreground).child(t("status.checking")))
    } else if model.latest_is_stale(id) {
      let error = model.latest_version_errors.get(id).cloned().unwrap_or_else(|| t("detail.cache_expired"));
      let retry_model = self.model.clone();
      let label = match (model.latest_versions.get(id), model.latest_checked_at(id)) {
        (Some(version), Some(at)) => tf("detail.stale", &[("version", version), ("time", &crate::platform::local_date_time(at))]),
        _ => t("detail.unavailable"),
      };
      h_flex().gap_2().child(div().text_color(theme.muted_foreground).child(label)).child(
        Button::new(SharedString::from(format!("retry-latest-{id}")))
          .ghost()
          .xsmall()
          .icon(IconName::RefreshCw)
          .accessibility_label(t("detail.retry"))
          .tooltip(tf("detail.retry_tooltip", &[("error", &error)]))
          .on_click(move |_, _, cx| retry_model.update(cx, |model, cx| model.check_latest_version(id, true, cx))),
      )
    } else if let Some(version) = model.latest_versions.get(id) {
      let tip = if id == "npm" { t("detail.latest_npm_tip") } else { t("detail.latest_tip") };
      let newer = model.has_update(tool);
      div().text_color(if newer { orange() } else { theme.foreground }).child(
        mono(version.clone())
          .id(SharedString::from(format!("latest-version-{id}")))
          .tooltip(move |window, cx| component::tooltip::Tooltip::new(tip.clone()).build(window, cx)),
      )
    } else {
      div().text_color(theme.muted_foreground).child("—")
    }
  }

  pub(super) fn installation_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let model = self.model.read(cx);
    let prepare_model = self.model.clone();
    v_flex()
      .gap_3()
      .p(px(20.))
      .border_t_1()
      .border_color(theme.border)
      .child(
        h_flex()
          .gap_2()
          .when(model.is_planning, |this| this.child(Spinner::new().small()))
          .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(if model.is_planning {
            t("activity.planning")
          } else {
            tf("bar.selected", &[("count", &model.selected.len().to_string())])
          }))
          .child(div().flex_1())
          .child(
            Button::new("review-plan")
              .primary()
              .label(t("bar.review"))
              .icon(IconName::ArrowRight)
              .disabled(model.busy() || model.selected.is_empty())
              .on_click(move |_, _, cx| prepare_model.update(cx, |model, cx| model.prepare(None, cx))),
          ),
      )
      .child(caption(t("bar.note"), cx).text_color(theme.muted_foreground.opacity(0.7)))
  }
}

fn installation_locations(title: String, installations: &[tendkit_protocol::Installation], cx: &App) -> impl IntoElement {
  let theme = cx.theme();
  v_flex().gap_2().child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(title)).children(installations.iter().map(|installed| {
    card(cx).w_full().min_w_0().p_3().child(
      v_flex()
        .min_w_0()
        .gap_2()
        .child(h_flex().gap_2().text_sm().child(Icon::new(IconName::Folder).size(px(13.))).child(installed.source.clone()))
        .child(
          div()
            .id(SharedString::from(format!("installation-{}", installed.path)))
            .min_w_0()
            .overflow_x_scroll()
            .child(mono(installed.path.clone()).whitespace_nowrap().text_xs().text_color(theme.muted_foreground)),
        )
        .when_some(installed.error.clone(), |item, error| item.child(div().text_xs().text_color(orange()).child(error))),
    )
  }))
}

fn detail_field(title: String, content: impl IntoElement, cx: &App) -> impl IntoElement {
  card(cx).flex_1().min_w(px(135.)).gap_2().p_4().text_size(px(13.)).child(div().text_color(cx.theme().muted_foreground).child(title)).child(content)
}
