use gpui_kit::component::tag::Tag;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
  component::{
    checkbox::Checkbox,
    scroll::{Scrollbar, ScrollbarMode},
    v_flex, ActiveTheme, Disableable, Icon, Sizable,
  },
  *,
};
use gpui_kit_assets::IconName as Lucide;
use tendkit_i18n::{t, tf};
use tendkit_model::{AppModel, ToolRow, UpdateStatus};
use tendkit_protocol::{StepAction, StepStatus};

pub fn orange() -> Hsla {
  crate::palette::warning_text()
}

pub fn green() -> Hsla {
  crate::palette::success_text()
}

pub fn tool_tint(id: &str, cx: &App) -> Hsla {
  match id {
    "homebrew" | "claude" => orange(),
    "node" => green(),
    "python" => hsla(210. / 360., 0.65, 0.56, 1.),
    "rust" => hsla(18. / 360., 0.7, 0.55, 1.),
    "npm" => hsla(0., 0.72, 0.52, 1.),
    "bun" => hsla(45. / 360., 0.92, 0.48, 1.),
    "codex" => cx.theme().foreground,
    _ => cx.theme().muted_foreground,
  }
}

pub fn tool_icon_name(id: &str) -> Lucide {
  match id {
    "homebrew" => Lucide::Package,
    "node" => Lucide::Hexagon,
    "python" => Lucide::Code,
    "rust" => Lucide::Settings,
    "npm" => Lucide::Layers,
    "bun" => Lucide::Zap,
    "codex" => Lucide::Terminal,
    "claude" => Lucide::Asterisk,
    _ => Lucide::Wrench,
  }
}

pub fn tool_icon(tool: &ToolRow, size: f32, cx: &App) -> impl IntoElement {
  let tint = tool_tint(tool.id, cx);
  div()
    .flex_none()
    .size(px(size))
    .rounded(px(size * 0.24))
    .bg(tint.opacity(0.09))
    .flex()
    .items_center()
    .justify_center()
    .child(Icon::new(tool_icon_name(tool.id)).size(px(size * 0.5)).text_color(tint))
}

pub fn selection_checkbox(model: &Entity<AppModel>, tool: &ToolRow, label: bool, cx: &App) -> impl IntoElement {
  let state = model.read(cx);
  let id = tool.id;
  let checkbox_model = model.clone();
  Checkbox::new(SharedString::from(format!("select-{id}")))
    .checked(state.selected.contains(id))
    .disabled(state.busy() || !state.can_manage(tool))
    .small()
    .when(label, |this| this.label(t("select.label")))
    .accessibility_label(tf("select.accessibility", &[("name", tool.name)]))
    .tooltip(if id == "npm" { t("select.npm_tooltip") } else { tf("select.tooltip", &[("name", tool.name)]) })
    .on_click(move |checked, _, cx| checkbox_model.update(cx, |model, cx| model.toggle_selected(id, *checked, cx)))
}

/// A rounded card background used for grouped details.
pub fn card(cx: &App) -> Div {
  div().rounded(px(12.)).bg(cx.theme().group_box)
}

pub fn caption(text: impl Into<SharedString>, cx: &App) -> Div {
  div().text_size(px(11.)).text_color(cx.theme().muted_foreground).child(text.into())
}

pub fn mono(text: impl Into<SharedString>) -> Div {
  div().font_family("Menlo").child(text.into())
}

/// A step outcome in the active language.
pub fn step_status_label(status: StepStatus) -> String {
  t(match status {
    StepStatus::Succeeded => "step_status.succeeded",
    StepStatus::Skipped => "step_status.skipped",
    StepStatus::Blocked => "step_status.blocked",
    StepStatus::Cancelled => "step_status.cancelled",
    StepStatus::Failed => "step_status.failed",
  })
}

/// What a plan step will do, in the active language.
pub fn step_action_label(action: StepAction) -> String {
  t(match action {
    StepAction::Skip => "step_action.skip",
    StepAction::Refresh => "step_action.refresh",
    StepAction::Update => "action.update",
    StepAction::Install => "action.install",
    StepAction::Remove => "action.remove",
  })
}

/// A status tag for a tool: installed state, or update availability for installed tools.
pub fn status_tag(model: &AppModel, tool: &ToolRow) -> Tag {
  if tool.is_system_python() {
    return Tag::secondary().small().child(t("detail.system_python"));
  }

  if !tool.scanned {
    return Tag::secondary().small().child(t("status.waiting"));
  }
  if tool.installed_version().is_none() {
    return if tool.installations.is_empty() {
      Tag::secondary().small().child(t("status.not_installed"))
    } else {
      Tag::danger().small().child(t("status.needs_attention"))
    };
  }
  match model.update_status(tool) {
    // npm ships with Node.js, so its newer release is informational.
    Some(UpdateStatus::Available { latest, .. }) if tool.id == "npm" => Tag::info().small().child(tf("status.with_node", &[("version", &latest)])),
    Some(UpdateStatus::Available { installed, latest }) => Tag::warning().small().child(format!("{installed} → {latest}")),
    Some(UpdateStatus::UpToDate) => Tag::success().small().child(t("status.up_to_date")),
    Some(UpdateStatus::Checking) => Tag::secondary().small().child(t("status.checking")),
    _ => Tag::info().small().child(t("status.installed")),
  }
}

pub(super) fn section_sidebar(cx: &App) -> Div {
  let theme = cx.theme();
  v_flex().w(px(216.)).flex_none().gap_4().px_3().py_4().bg(theme.title_bar).border_r_1().border_color(theme.sidebar_border)
}

pub(super) fn scroll_region(id: &'static str, content: impl IntoElement, window: &mut Window, cx: &mut App) -> impl IntoElement {
  let handle = window.use_keyed_state(id, cx, |_, _| ScrollHandle::default()).read(cx).clone();
  div()
    .relative()
    .flex_1()
    .min_w_0()
    .min_h_0()
    .child(div().id(id).size_full().overflow_y_scroll().track_scroll(&handle).child(content))
    .child(Scrollbar::vertical(&handle).mode(ScrollbarMode::Always))
}
