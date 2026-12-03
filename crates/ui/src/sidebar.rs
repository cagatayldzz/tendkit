use super::{Destination, Workspace};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
  component::{
    button::{Button, ButtonCustomVariant, ButtonVariants},
    v_flex, ActiveTheme, Icon, IconName, Sizable,
  },
  *,
};
use gpui_kit_assets::IconName as Lucide;

impl Workspace {
  pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
    let theme = cx.theme().clone();
    v_flex()
      .id("sidebar")
      .w(px(56.))
      .h_full()
      .flex_none()
      .items_center()
      .py_3()
      .gap_2()
      .bg(theme.title_bar)
      .border_r_1()
      .border_color(theme.sidebar_border)
      .child(self.navigation_button(Destination::Tools, cx))
      .child(self.navigation_button(Destination::Doctor, cx))
      .child(self.navigation_button(Destination::Disk, cx))
      .child(div().flex_1())
      .child(self.navigation_button(Destination::Settings, cx))
  }

  fn navigation_button(&self, destination: Destination, cx: &mut Context<Self>) -> Button {
    let (id, icon) = match destination {
      Destination::Tools => ("sidebar-tools", Icon::new(Lucide::Boxes)),
      Destination::Doctor => ("sidebar-doctor", Icon::new(Lucide::Terminal)),
      Destination::Disk => ("sidebar-disk", Icon::new(Lucide::HardDrive)),
      Destination::Settings => ("sidebar-settings", Icon::new(IconName::Settings)),
    };
    let theme = cx.theme();
    let selected = self.destination == destination;
    let (selected_bg, hover_bg) = if theme.is_dark() { (rgb(0x32373f), rgb(0x171c22)) } else { (rgb(0xd8dee4), rgb(0xeaeef2)) };
    let variant = ButtonCustomVariant::new(cx)
      .foreground(theme.muted_foreground)
      .hover(if selected { selected_bg } else { hover_bg }.into())
      .active(selected_bg.into());
    let title = destination.title();
    Button::new(id)
      .custom(variant)
      .large()
      .size(px(40.))
      .rounded_lg()
      .icon(icon.size(px(20.)))
      .accessibility_label(title.clone())
      .tooltip(title)
      .when(selected, |button| button.bg(selected_bg))
      .on_click(cx.listener(move |this, _, _, cx| this.navigate(destination, cx)))
  }
}
