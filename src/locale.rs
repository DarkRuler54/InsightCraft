use eframe::egui::*;
use std::cell::Cell;
thread_local! {static EN:Cell<bool>=const{Cell::new(false)};static DARK:Cell<bool>=const{Cell::new(false)};}
pub fn set(en: bool, dark: bool, ctx: &Context) {
    EN.set(en);
    DARK.set(dark);
    if ctx.style().visuals.dark_mode != dark {
        crate::ui::apply_theme(ctx, dark);
    }
}
pub fn english() -> bool {
    EN.get()
}
pub fn dark() -> bool {
    DARK.get()
}
pub fn tr<'a>(de: &'a str, en: &'a str) -> &'a str {
    if EN.get() {
        en
    } else {
        de
    }
}
pub fn ops() -> &'static [&'static str; 14] {
    if !english() {
        return &crate::model::OPS;
    }
    &crate::model::OP_LABELS_EN
}
pub fn options(id: Id) -> Option<&'static [&'static str]> {
    if !english() {
        return None;
    }
    if id == Id::new("fo") || id == Id::new("step_ops") {
        Some(ops())
    } else if id == Id::new("agg") || id == Id::new("agg2") {
        Some(&crate::model::AGG_LABELS_EN)
    } else if id == Id::new("period") {
        Some(&crate::model::PERIOD_LABELS_EN)
    } else {
        None
    }
}
pub fn set_worker(en: bool) {
    EN.set(en)
}

/// Keep the printable page independent of the editor theme.
pub struct CanvasPalette(bool);
pub fn canvas() -> CanvasPalette {
    CanvasPalette(DARK.replace(false))
}
impl Drop for CanvasPalette {
    fn drop(&mut self) {
        DARK.set(self.0)
    }
}
