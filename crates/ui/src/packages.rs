//! What is installed globally through each tool, shown under catalog rows and in
//! the details panel.

use super::{components::mono, Workspace};
use gpui_kit::{
  component::{h_flex, spinner::Spinner, tag::Tag, v_flex, ActiveTheme, Sizable},
  *,
};
use std::{
  collections::{HashMap, HashSet},
  path::PathBuf,
  time::SystemTime,
};
use tendkit_i18n::{t, tf};
use tendkit_model::ToolRow;
use tendkit_storage::packages::{self, Package, PackageKind, Roots, Target};

#[derive(Default)]
pub(super) struct Packages {
  /// `None` while the listing is being read.
  listings: HashMap<&'static str, Option<Vec<Package>>>,
  expanded: HashSet<&'static str>,
  /// The scan the listings were read after.
  scan: Option<SystemTime>,
}

impl Packages {
  pub(super) fn is_expanded(&self, id: &str) -> bool {
    self.expanded.contains(id)
  }

  /// The button label, with the item count once it is known.
  pub(super) fn label(&self, id: &str) -> String {
    match self.listings.get(id) {
      Some(Some(packages)) => tf("packages.title_count", &[("count", &packages.len().to_string())]),
      _ => t("packages.title"),
    }
  }
}

impl Workspace {
  pub(super) fn toggle_packages(&mut self, id: &'static str, cx: &mut Context<Self>) {
    if !self.packages.expanded.remove(id) {
      self.packages.expanded.insert(id);
      // Opening reads again, so packages installed since the last look appear.
      if matches!(self.packages.listings.get(id), Some(Some(_))) {
        self.packages.listings.remove(id);
      }
    }
    cx.notify();
  }

  /// Starts reading the listings that are on screen and not yet known.
  pub(super) fn load_packages(&mut self, cx: &mut Context<Self>) {
    let model = self.model.read(cx);
    if model.is_scanning {
      return;
    }
    let scan = model.last_scan;
    if self.packages.scan != scan {
      self.packages.scan = scan;
      self.packages.listings.clear();
    }
    let wanted: Vec<_> = self
      .packages
      .expanded
      .iter()
      .copied()
      .chain(self.focused_tool)
      .filter(|id| !self.packages.listings.contains_key(id))
      .filter_map(|id| {
        let tool = model.tool(id)?;
        let primary = tool.primary()?;
        Some((tool.id, PathBuf::from(&primary.path), primary.version.clone(), tool.is_system_python()))
      })
      .collect();
    for (id, binary, version, system) in wanted {
      if self.packages.listings.insert(id, None).is_some() {
        continue;
      }
      let task = cx.background_executor().spawn(async move {
        let roots = Roots::from_env(&tendkit_storage::paths::home_dir());
        packages::discover(Target { tool: id, binary: &binary, version: version.as_deref(), system }, &roots)
      });
      cx.spawn(async move |this, cx| {
        let found = task.await;
        let _ = this.update(cx, |this, cx| {
          if this.packages.scan == scan {
            this.packages.listings.insert(id, Some(found));
            cx.notify();
          }
        });
      })
      .detach();
    }
  }

  pub(super) fn package_list(&self, tool: &ToolRow, cx: &App) -> Div {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let list = v_flex().w_full().min_w_0().gap_1();
    let Some(Some(packages)) = self.packages.listings.get(tool.id) else {
      return list.child(h_flex().gap_2().child(Spinner::new().xsmall()).child(div().text_xs().text_color(muted).child(t("packages.loading"))));
    };
    let list = match tool.id {
      "homebrew" => list.child(div().text_xs().text_color(muted).child(t("packages.homebrew_note"))),
      _ => list,
    };
    if packages.is_empty() {
      return list.child(div().text_xs().text_color(muted).child(t("packages.empty")));
    }
    list.children(packages.iter().map(|package| {
      h_flex()
        .w_full()
        .min_w_0()
        .gap_2()
        .py_1()
        .border_b_1()
        .border_color(theme.border.opacity(0.5))
        .child(div().flex_1().min_w_0().truncate().text_sm().child(package.name.clone()))
        .children(package.version.clone().map(|version| mono(version).text_xs().text_color(muted)))
        .child(Tag::secondary().small().child(t(kind_key(package.kind))))
    }))
  }
}

fn kind_key(kind: PackageKind) -> &'static str {
  match kind {
    PackageKind::Formula => "packages.formula",
    PackageKind::Cask => "packages.cask",
    PackageKind::Package => "packages.package",
    PackageKind::Plugin => "packages.plugin",
    PackageKind::Skill => "packages.skill",
    PackageKind::McpServer => "packages.mcp_server",
    PackageKind::Agent => "packages.agent",
    PackageKind::Command => "packages.command",
  }
}
