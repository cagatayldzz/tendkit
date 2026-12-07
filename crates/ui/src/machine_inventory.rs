use super::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
  component::{
    button::{Button, ButtonVariants},
    h_flex,
    tag::Tag,
    v_flex, ActiveTheme, Icon, Sizable,
  },
  *,
};
use gpui_kit_assets::IconName as Lucide;
use std::path::PathBuf;
use tendkit_i18n::{t, tf};
use tendkit_storage::inventory::{self, InventoryEntry, InventoryKind};

const PAGE_SIZE: usize = 100;

#[derive(Default)]
pub(super) struct MachineInventory {
  entries: Option<Vec<InventoryEntry>>,
  paths: Vec<PathBuf>,
  pub(super) loading: bool,
  extra_visible: usize,
}

impl Workspace {
  pub(super) fn scan_machine_inventory(&mut self, force: bool, cx: &mut Context<Self>) {
    if self.machine_inventory.loading {
      return;
    }
    let paths: Vec<PathBuf> = self.model.read(cx).scan_path_entries.as_ref().map_or_else(
      || std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default(),
      |paths| paths.iter().map(PathBuf::from).collect(),
    );
    if !force && self.machine_inventory.entries.is_some() && self.machine_inventory.paths == paths {
      return;
    }
    self.machine_inventory.paths = paths.clone();
    self.machine_inventory.loading = true;
    let task = cx.background_executor().spawn(async move { inventory::discover(&tendkit_storage::paths::home_dir(), paths) });
    cx.spawn(async move |this, cx| {
      let entries = task.await;
      let _ = this.update(cx, |this, cx| {
        this.machine_inventory.entries = Some(entries);
        this.machine_inventory.loading = false;
        this.machine_inventory.extra_visible = 0;
        cx.notify();
      });
    })
    .detach();
    cx.notify();
  }

  pub(super) fn reset_machine_page(&mut self) {
    self.machine_inventory.extra_visible = 0;
  }

  pub(super) fn render_machine_inventory(&self, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let query = self.query(cx);
    let inventory = &self.machine_inventory;
    let entries: Vec<_> = inventory
      .entries
      .as_deref()
      .unwrap_or_default()
      .iter()
      .filter(|entry| query.is_empty() || entry.name.to_lowercase().contains(&query) || entry.path.to_string_lossy().to_lowercase().contains(&query))
      .collect();
    let visible = PAGE_SIZE.saturating_add(inventory.extra_visible);
    let mut rows = v_flex().rounded(px(10.)).border_1().border_color(theme.border);
    for (index, entry) in entries.iter().take(visible).enumerate() {
      let path = entry.path.clone();
      let (label, icon) = match entry.kind {
        InventoryKind::Command => ("inventory.command", Lucide::Terminal),
        InventoryKind::Application => ("inventory.application", Lucide::AppWindow),
      };
      rows = rows.child(
        h_flex()
          .gap_3()
          .px_3()
          .py_2()
          .when(index > 0, |row| row.border_t_1().border_color(theme.border))
          .child(Icon::new(icon).size(px(17.)).text_color(theme.blue))
          .child(
            v_flex()
              .flex_1()
              .min_w_0()
              .gap_1()
              .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).truncate().child(entry.name.clone()))
              .child(div().text_xs().text_color(theme.muted_foreground).truncate().child(super::components::mono(path.display().to_string()))),
          )
          .child(Tag::secondary().small().child(t(label)))
          .child(
            Button::new(SharedString::from(format!("inventory-reveal-{index}")))
              .ghost()
              .small()
              .icon(Lucide::FolderOpen)
              .label(t(if cfg!(target_os = "macos") { "disk.reveal" } else { "disk.reveal_other" }))
              .on_click(move |_, _, cx| cx.reveal_path(&path)),
          ),
      );
    }
    v_flex()
      .p_5()
      .gap_3()
      .child(div().text_xs().text_color(theme.muted_foreground).child(t(if cfg!(target_os = "macos") {
        "inventory.scope_mac"
      } else {
        "inventory.scope"
      })))
      .child(div().text_sm().child(if inventory.loading {
        t("inventory.loading")
      } else {
        tf("inventory.count", &[("count", &entries.len().to_string())])
      }))
      .when(!entries.is_empty(), |view| view.child(rows))
      .when(entries.is_empty() && !inventory.loading, |view| view.child(div().p_5().text_center().child(t("inventory.empty"))))
      .when(entries.len() > visible, |view| {
        view.child(Button::new("inventory-more").outline().small().label(t("disk.more")).on_click(cx.listener(|this, _, _, cx| {
          this.machine_inventory.extra_visible = this.machine_inventory.extra_visible.saturating_add(PAGE_SIZE);
          cx.notify();
        })))
      })
  }
}
