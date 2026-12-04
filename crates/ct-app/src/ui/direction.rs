//! Reading direction of the user interface.
//!
//! Right-to-left languages mirror the editor's shell: the tool tabs and drawer move to
//! the right edge and the properties to the left, rows of controls run from the right,
//! text is right-aligned and menus open toward the left. The timeline, the preview with
//! its transport bar and level or waveform displays keep their left-to-right time axis,
//! as media software usually does.
//!
//! The direction is stored per egui context, so tests with different languages can run
//! side by side.

use egui::{Align, Context, Id, InnerResponse, Layout, Panel, RectAlign, Ui};

fn key() -> Id {
    Id::new("cinetake-ui-right-to-left")
}

/// Sets the reading direction for the following passes.
pub fn set_rtl(ctx: &Context, rtl: bool) {
    if is_rtl(ctx) != rtl {
        ctx.data_mut(|data| data.insert_temp(key(), rtl));
    }
}

/// Whether the interface currently reads right to left.
pub fn is_rtl(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(key()).unwrap_or(false))
}

/// Runs `add` in a layout that reads in the interface direction. In right-to-left
/// languages the content stacks top-down, aligned to the right, and every
/// `ui.horizontal` inside it runs from the right (egui derives that from the parent).
pub fn content<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    if is_rtl(ui.ctx()) && !ui.layout().prefer_right_to_left() {
        ui.with_layout(Layout::top_down(Align::Max), add).inner
    } else {
        add(ui)
    }
}

/// Wraps the content closure of a window, modal or popup so it reads in the interface
/// direction: `Modal::new(id).show(ctx, mirrored(|ui| { … }))`.
pub fn mirrored<R>(add: impl FnOnce(&mut Ui) -> R) -> impl FnOnce(&mut Ui) -> R {
    move |ui| content(ui, add)
}

/// `show` for windows, modals and panels whose content reads in the interface
/// direction ([`content`]).
pub trait ShowMirrored {
    type Output<R>;
    type Target<'u>;

    fn show_mirrored<R>(
        self,
        target: Self::Target<'_>,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> Self::Output<R>;
}

impl ShowMirrored for egui::Modal {
    type Output<R> = egui::ModalResponse<R>;
    type Target<'u> = &'u Context;

    fn show_mirrored<R>(
        self,
        ctx: &Context,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> egui::ModalResponse<R> {
        self.show(ctx, mirrored(add_contents))
    }
}

impl ShowMirrored for egui::Window<'_> {
    type Output<R> = Option<InnerResponse<Option<R>>>;
    type Target<'u> = &'u Context;

    fn show_mirrored<R>(
        self,
        ctx: &Context,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> Option<InnerResponse<Option<R>>> {
        self.show(ctx, mirrored(add_contents))
    }
}

impl ShowMirrored for Panel {
    type Output<R> = InnerResponse<R>;
    type Target<'u> = &'u mut Ui;

    fn show_mirrored<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        self.show(ui, mirrored(add_contents))
    }
}

/// Like [`Ui::vertical`], aligned to the reading start.
pub fn vertical<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    if is_rtl(ui.ctx()) {
        // Like egui's own `vertical`: the remaining space, so text is not squeezed.
        ui.scope_builder(
            egui::UiBuilder::new().layout(Layout::top_down(Align::Max)),
            add,
        )
    } else {
        ui.vertical(add)
    }
}

/// Layout for controls placed at the end of a row (OK/Cancel, trailing buttons).
/// Left to right this is the right edge; right to left the left edge.
pub fn trailing(ui: &Ui) -> Layout {
    if is_rtl(ui.ctx()) {
        Layout::left_to_right(Align::Center)
    } else {
        Layout::right_to_left(Align::Center)
    }
}

/// Layout for a row that starts at the reading start.
pub fn leading(ui: &Ui) -> Layout {
    if is_rtl(ui.ctx()) {
        Layout::right_to_left(Align::Center)
    } else {
        Layout::left_to_right(Align::Center)
    }
}

/// Side panel at the reading start (left, or right in right-to-left languages).
pub fn start_panel(ctx: &Context, id: impl Into<Id>) -> Panel {
    if is_rtl(ctx) {
        Panel::right(id)
    } else {
        Panel::left(id)
    }
}

/// Side panel at the reading end (right, or left in right-to-left languages).
pub fn end_panel(ctx: &Context, id: impl Into<Id>) -> Panel {
    if is_rtl(ctx) {
        Panel::left(id)
    } else {
        Panel::right(id)
    }
}

/// [`egui::Grid::show`] that also works inside a right-to-left layout.
///
/// egui grids only lay out left to right (they assert so in debug builds and lose
/// their first row otherwise). Inside a mirrored area the grid gets a left-to-right
/// scope; callers that want mirrored columns add their cells in reverse order
/// (see [`cells`]).
pub trait GridExt {
    fn show_in_direction<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R>;
}

impl GridExt for egui::Grid {
    fn show_in_direction<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        if ui.layout().prefer_right_to_left() {
            ui.scope_builder(
                egui::UiBuilder::new().layout(Layout::top_down(Align::Min)),
                |ui| self.show(ui, add_contents),
            )
            .inner
        } else {
            self.show(ui, add_contents)
        }
    }
}

/// Adds a label cell and a value cell of a grid row in reading order: right to left,
/// the value comes first so the label ends up in the right column.
pub fn cells<R>(ui: &mut Ui, label: impl FnOnce(&mut Ui), value: impl FnOnce(&mut Ui) -> R) -> R {
    let value = if is_rtl(ui.ctx()) {
        let value = value(ui);
        label(ui);
        value
    } else {
        label(ui);
        value(ui)
    };
    ui.end_row();
    value
}

/// Alignment of a menu that drops down from a button.
pub fn menu_align(ctx: &Context) -> RectAlign {
    if is_rtl(ctx) {
        RectAlign::BOTTOM_END
    } else {
        RectAlign::BOTTOM_START
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_is_per_context_and_mirrors_panels_and_rows() {
        let ltr = Context::default();
        let rtl = Context::default();
        set_rtl(&rtl, true);
        assert!(!is_rtl(&ltr));
        assert!(is_rtl(&rtl));

        let mut sides = Vec::new();
        for ctx in [&ltr, &rtl] {
            ctx.run_ui(Default::default(), |ui| {
                assert_eq!(
                    trailing(ui).main_dir() == egui::Direction::LeftToRight,
                    is_rtl(ui.ctx())
                );
                assert_eq!(
                    leading(ui).main_dir() == egui::Direction::RightToLeft,
                    is_rtl(ui.ctx())
                );
                let rects = [
                    start_panel(ui.ctx(), "start")
                        .exact_size(50.0)
                        .show(ui, |_| ())
                        .response
                        .rect,
                    end_panel(ui.ctx(), "end")
                        .exact_size(50.0)
                        .show(ui, |_| ())
                        .response
                        .rect,
                ];
                content(ui, |ui| {
                    // The space beside the panels, before anything is added.
                    let area = ui.available_rect_before_wrap();
                    // The label inside the row, not the row's full-width allocation.
                    let row = ui.horizontal(|ui| ui.label("x").rect).inner;
                    let label = ui.label("y").rect;
                    sides.push((rects, row, label, area));
                });
            })
            .drop_without_applying_deltas();
        }
        let (
            (ltr_panels, ltr_row, ltr_label, ltr_area),
            (rtl_panels, rtl_row, rtl_label, rtl_area),
        ) = (sides[0], sides[1]);
        assert!(ltr_panels[0].center().x < ltr_panels[1].center().x);
        assert!(rtl_panels[0].center().x > rtl_panels[1].center().x);
        // Content hugs the reading start.
        assert!((ltr_label.left() - ltr_area.left()).abs() < 1.0);
        assert!((rtl_label.right() - rtl_area.right()).abs() < 1.0);
        assert!(ltr_row.left() <= ltr_area.left() + 1.0);
        assert!(rtl_row.right() >= rtl_area.right() - 1.0);
        set_rtl(&rtl, false);
        assert!(!is_rtl(&rtl));
    }
}
