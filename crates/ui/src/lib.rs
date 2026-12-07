//! The TendKit interface: the workspace window content, its views, and the
//! application-level actions, built with GPUI Kit.

mod assets;
mod catalog;
mod components;
mod disk;
mod disk_cleanup;
mod machine_inventory;
mod palette;
mod plan;
mod platform;
mod progress;
mod settings;
mod sidebar;
mod tool_detail;

use gpui_kit::{
  component::{
    h_flex,
    input::{InputEvent, InputState},
    v_flex, ActiveTheme, Theme, ThemeMode, TitleBar, WindowExt,
  },
  *,
};
use std::{borrow::Cow, time::SystemTime};
use tendkit_i18n::{t, tf};
use tendkit_model::{AppModel, AppUpdate, ThemeChoice, APP_UPDATES_ENABLED};

pub use assets::Assets;

actions!(tendkit, [Quit, ScanAgain, Hide, HideOthers, ShowAll, Minimize, Zoom]);
actions!(workspace, [SelectPrevious, SelectNext]);

const CONTEXT: &str = "Workspace";
/// Shared toolbar height; the sidebar starts below the same band.
pub const TOOLBAR_HEIGHT: Pixels = px(40.);

/// The Geist typeface (SIL Open Font License, see `assets/fonts/OFL.txt`).
const GEIST: [&[u8]; 4] = [
  include_bytes!("../assets/fonts/Geist-Regular.ttf"),
  include_bytes!("../assets/fonts/Geist-Medium.ttf"),
  include_bytes!("../assets/fonts/Geist-SemiBold.ttf"),
  include_bytes!("../assets/fonts/Geist-Bold.ttf"),
];

/// Makes Geist the interface font. Without it the system font stays, so a failure is only logged.
pub fn install_fonts(cx: &mut App) {
  match cx.text_system().add_fonts(GEIST.iter().map(|font| Cow::Borrowed(*font)).collect()) {
    Ok(()) => {}
    Err(error) => eprintln!("Could not load the Geist font: {error}"),
  }
}

/// Follows the system appearance and applies the GitHub Primer palette.
fn apply_theme(choice: ThemeChoice, window: &mut Window, cx: &mut App) {
  match choice {
    ThemeChoice::System => Theme::sync_system_appearance(Some(window), cx),
    ThemeChoice::Light => Theme::change(ThemeMode::Light, Some(window), cx),
    ThemeChoice::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
  }
  Theme::update(cx, |theme| {
    let dark = theme.is_dark();
    palette::apply_theme(theme, dark);
  });
  window.refresh();
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Destination {
  Tools,
  Disk,
  Settings,
}

impl Destination {
  pub fn title(self) -> String {
    t(match self {
      Self::Tools => "nav.tools",
      Self::Disk => "disk.title",
      Self::Settings => "nav.settings",
    })
  }

  /// Only the tool catalog lists tools, with search, a count, and arrow-key selection.
  pub fn is_tool_catalog(self) -> bool {
    self == Self::Tools
  }
}

pub struct Workspace {
  model: Entity<AppModel>,
  destination: Destination,
  catalog_filter: catalog::CatalogFilter,
  machine_inventory: machine_inventory::MachineInventory,
  search: Entity<InputState>,
  focused_tool: Option<&'static str>,
  /// The tool and scan state the latest version was last requested for.
  latest_request: Option<(&'static str, bool, Option<SystemTime>)>,
  disk_cleanup: Option<Entity<disk_cleanup::DiskCleanup>>,
  disk_browsing: bool,
  disk_visible: usize,
  disk_search: Entity<InputState>,
  disk_sort_name: bool,
  disk_show_hidden: bool,
  disk_show_skipped: bool,
  /// The release the user was last notified about, so each one is announced once.
  notified_update: Option<String>,
  /// Whether the run progress dialog is currently open.
  progress_open: bool,
  applied_theme: ThemeChoice,
  focus_handle: FocusHandle,
  _subscriptions: Vec<Subscription>,
}

impl Workspace {
  pub fn new(model: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
    cx.bind_keys([KeyBinding::new("up", SelectPrevious, Some(CONTEXT)), KeyBinding::new("down", SelectNext, Some(CONTEXT))]);
    let applied_theme = model.read(cx).theme_choice();
    apply_theme(applied_theme, window, cx);
    let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("search.placeholder")));
    let disk_search = cx.new(|cx| InputState::new(window, cx).placeholder(t("disk.search")));
    let subscriptions = vec![
      cx.subscribe(&disk_search, |this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
          this.disk_visible = 100;
          cx.notify();
        }
      }),
      cx.observe_window_appearance(window, |this, window, cx| apply_theme(this.applied_theme, window, cx)),
      cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
          this.reset_machine_page();
          cx.notify();
        }
      }),
      cx.observe_in(&model, window, |this, model, window, cx| {
        if model.read(cx).show_plan && !window.has_active_dialog(cx) {
          this.open_plan(window, cx);
        }
        let running = model.read(cx).is_executing || model.read(cx).run_status.is_some();
        if running && !this.progress_open && !window.has_active_dialog(cx) {
          this.open_progress(window, cx);
        }
        let theme = model.read(cx).theme_choice();
        if theme != this.applied_theme {
          this.applied_theme = theme;
          apply_theme(theme, window, cx);
        }
        this.announce_app_update(window, cx);
        cx.notify();
      }),
    ];
    let focus_handle = cx.focus_handle();
    focus_handle.focus(window, cx);
    Self {
      model,
      destination: Destination::Tools,
      catalog_filter: catalog::CatalogFilter::default(),
      machine_inventory: machine_inventory::MachineInventory::default(),
      search,
      focused_tool: None,
      latest_request: None,
      disk_cleanup: None,
      disk_browsing: !cfg!(any(target_os = "macos", target_os = "linux")),
      disk_visible: 100,
      disk_search,
      disk_sort_name: false,
      disk_show_hidden: true,
      disk_show_skipped: false,
      notified_update: None,
      progress_open: false,
      applied_theme,
      focus_handle,
      _subscriptions: subscriptions,
    }
  }

  fn query(&self, cx: &App) -> String {
    self.search.read(cx).value().trim().to_lowercase()
  }

  /// Tools shown for the current destination and search, in category order.
  pub(crate) fn visible_tools(&self, cx: &App) -> Vec<tendkit_model::ToolRow> {
    let query = self.query(cx);
    let model = self.model.read(cx);
    tendkit_model::ToolCategory::ALL
      .iter()
      .flat_map(|category| model.tools.iter().filter(move |t| t.id != "npm" && t.category() == *category))
      .filter(|tool| {
        (!self.destination.is_tool_catalog() || self.catalog_filter.includes(tool, model)) && {
          query.is_empty() || {
            let companion = match tool.id {
              "node" => "npm",
              "rust" => "cargo",
              _ => "",
            };
            let haystack = format!("{} {} {} {companion}", tool.name, tool.subtitle(), tool.primary().map(|i| i.source.as_str()).unwrap_or(""));
            haystack.to_lowercase().contains(&query)
          }
        }
      })
      .cloned()
      .collect()
  }

  /// Shows a notification once for each newly found TendKit release.
  fn announce_app_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    if !APP_UPDATES_ENABLED {
      return;
    }
    let AppUpdate::Available(release) = self.model.read(cx).app_update.clone() else { return };
    if self.notified_update.as_deref() == Some(release.version.as_str()) {
      return;
    }
    self.notified_update = Some(release.version.clone());
    window.push_notification(
      component::notification::Notification::info(tf("notify.update_body", &[("version", &release.version)])).title(t("notify.update_title")),
      cx,
    );
  }

  fn navigate(&mut self, destination: Destination, cx: &mut Context<Self>) {
    if destination == Destination::Disk && self.model.read(cx).disk.path.as_os_str().is_empty() {
      let path = tendkit_storage::paths::home_dir();
      self.model.update(cx, |model, cx| model.scan_disk(path, cx));
    }
    if self.destination != destination && destination.is_tool_catalog() {
      self.catalog_filter = catalog::CatalogFilter::All;
    }
    self.destination = destination;
    self.focused_tool = None;
    cx.notify();
  }

  fn focus_tool(&mut self, id: &'static str, cx: &mut Context<Self>) {
    self.focused_tool = Some(id);
    cx.notify();
  }

  fn move_selection(&mut self, offset: isize, cx: &mut Context<Self>) {
    let ids: Vec<_> = self.visible_tools(cx).iter().map(|t| t.id).collect();
    if ids.is_empty() || !self.destination.is_tool_catalog() {
      return;
    }
    let index = self.focused_tool.and_then(|id| ids.iter().position(|i| *i == id));
    let next = match (index, offset < 0) {
      (Some(i), true) => i.saturating_sub(1),
      (None, true) => ids.len() - 1,
      (Some(i), false) => (i + 1).min(ids.len() - 1),
      (None, false) => 0,
    };
    self.focus_tool(ids[next], cx);
  }

  /// Checks the focused tool's latest version when the tool or scan state changes.
  fn request_latest_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    let Some(id) = self.focused_tool else { return };
    let model = self.model.read(cx);
    let key = (id, model.is_scanning, model.last_scan);
    if self.latest_request == Some(key) {
      return;
    }
    self.latest_request = Some(key);
    let model = self.model.clone();
    cx.defer_in(window, move |_, _, cx| {
      model.update(cx, |model, cx| {
        model.check_latest_version(id, false, cx);
        if id == "node" {
          model.check_latest_version("npm", false, cx);
        }
      })
    });
  }

  fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme();
    TitleBar::new().h(TOOLBAR_HEIGHT).bg(theme.title_bar).border_b_1().border_color(theme.title_bar_border)
  }
}

impl Render for Workspace {
  fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    self.request_latest_version(window, cx);
    let theme = cx.theme().clone();
    let content = match self.destination {
      Destination::Tools => self.render_catalog(window, cx).into_any_element(),
      Destination::Disk => self.render_disk(window, cx).into_any_element(),
      Destination::Settings => self.render_settings().into_any_element(),
    };
    v_flex()
      .id("workspace")
      .key_context(CONTEXT)
      .track_focus(&self.focus_handle)
      .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.move_selection(-1, cx)))
      .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.move_selection(1, cx)))
      .size_full()
      .bg(theme.background)
      .text_color(theme.foreground)
      .child(self.toolbar(cx))
      .child(h_flex().flex_1().min_h_0().w_full().child(self.render_sidebar(cx)).child(div().flex_1().min_w_0().h_full().child(content)))
  }
}
