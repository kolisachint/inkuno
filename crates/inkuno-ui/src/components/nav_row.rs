//! Navigation rows of the sidebar. `.row` in the Quiet sidebar: 30 px, an 18 px icon, the label, an optional key
//! hint at the right. Selected (v6.2), the accent wash, an accent icon and a 3 px accent bar at the left; hovered,
//! the hover token.

use gpui::{Div, InteractiveElement, Stateful, div, prelude::*, svg};

use crate::theme::Theme;

/// A row of the Quiet sidebar: 30 px, an 18 px icon 9 px before the 13 px label (text at 85 %), an optional
/// key hint at the right. Selected, the accent wash with the full text in medium weight, the icon in accent
/// and a 3 px accent bar at the left edge (v6.2 `.row.sel::before`); hovered, the hover token.
pub fn nav_row(
    id: &'static str,
    icon: &'static str,
    label: String,
    key: String,
    on: bool,
    t: Theme,
) -> Stateful<Div> {
    let ink = if on { t.text } else { t.text.opacity(0.85) };
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .h(t.px(30.))
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .gap(t.px(9.))
        .px(t.px(8.))
        .rounded(t.large())
        .text_size(t.px(13.))
        .text_color(ink)
        .cursor_pointer()
        .relative()
        .when(on, |d| {
            d.bg(t.accent_soft)
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(
                    div()
                        .debug_selector(|| "nav-current-place".into())
                        .absolute()
                        .left_0()
                        .top(t.px(7.))
                        .bottom(t.px(7.))
                        .w(t.px(3.))
                        .rounded_r(t.px(3.))
                        .bg(t.accent),
                )
        })
        .when(!on, |d| d.hover(|s| s.bg(t.hover)))
        .child(
            svg()
                .path(icon)
                .size(t.px(18.))
                .flex_none()
                .text_color(if on { t.accent } else { ink }),
        )
        .child(div().flex_1().min_w_0().truncate().child(label))
        .when(!key.is_empty(), |d| {
            d.child(
                div()
                    .flex_none()
                    .text_size(t.px(11.))
                    .text_color(t.soft)
                    .child(key),
            )
        })
}

/// The count of a sidebar row as an accent pill (v6.2 `.cnt.due`): the tasks due today or overdue.
pub fn due_badge(count: usize, t: Theme) -> Div {
    div()
        .flex_none()
        .min_w(t.px(18.))
        .h(t.px(18.))
        .px(t.px(5.))
        .rounded(t.px(9.))
        .bg(t.accent_soft)
        .text_color(t.accent)
        .text_size(t.px(11.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(count.to_string())
}
