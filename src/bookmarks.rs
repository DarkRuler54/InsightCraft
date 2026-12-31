//! Page-local filter bookmarks and drillthrough to a second report page.
use crate::*;
use locale::tr;

impl Page {
    fn replace_page_filters(&mut self, filters: Vec<Filter>) {
        // Unrelated filters must not turn a visual selection into a manual
        // filter. Only retain ownership of a single, unchanged selection.
        for c in &mut self.charts {
            let Some(op) = c.design.click_op else {
                continue;
            };
            let matching =
                |f: &&Filter| f.op == op && f.table == c.axis_table() && Some(f.col) == c.x;
            let mut before = self.filters.iter().filter(matching);
            let mut after = filters.iter().filter(matching);
            if !matches!((before.next(), after.next()), (Some(a), Some(b)) if a == b)
                || before.next().is_some()
                || after.next().is_some()
            {
                c.design.click_op = None;
            }
        }
        self.filters = filters;
    }
}

impl Studio {
    fn save_bookmark(&mut self) -> Result<(), String> {
        let name = self.bookmark_name.trim().to_owned();
        let p = &self.book.pages[self.page];
        if name.is_empty()
            || name.len() > 128
            || p.bookmarks.len() >= 64
            || p.bookmarks
                .iter()
                .any(|b| b.name.to_lowercase() == name.to_lowercase())
        {
            return Err(tr(
                "Einen neuen Namen bis 128 Byte wählen. Maximal 64 Lesezeichen pro Seite.",
                "Choose a new name up to 128 bytes. Up to 64 bookmarks per page.",
            )
            .into());
        }
        let filters = p.filters.clone();
        self.mark();
        self.book.pages[self.page]
            .bookmarks
            .push(Bookmark { name, filters });
        self.bookmark_name.clear();
        Ok(())
    }
    fn apply_bookmark(&mut self, index: usize) {
        let page = &self.book.pages[self.page];
        let filters = page.bookmarks[index].filters.clone();
        if filters != page.filters {
            self.mark();
            self.book.pages[self.page].replace_page_filters(filters);
        }
    }
    pub fn transfer_filters(&mut self, target: usize) {
        if target == self.page || target >= self.book.pages.len() {
            return;
        }
        let mut filters = self.book.pages[target].filters.clone();
        for f in &self.book.pages[self.page].filters {
            if !filters.contains(f) {
                filters.push(f.clone())
            }
        }
        if self.book.pages[target].filters != filters {
            self.mark();
            self.book.pages[target].replace_page_filters(filters);
        }
        self.switch_page(target);
        self.filters_open = true;
    }
    pub fn bookmarks_ui(&mut self, ui: &mut Ui) {
        ui.separator();
        if self.book.pages.len() > 1 && !self.book.pages[self.page].filters.is_empty() {
            let mut selected = None;
            ui.menu_button(tr("Mit Filtern zu …", "Go with filters …"), |ui| {
                for (i, p) in self.book.pages.iter().enumerate() {
                    if i != self.page && ui.button(&p.name).clicked() {
                        selected = Some(i);
                        ui.close_menu();
                    }
                }
            });
            ui.small(tr(
                "Strg+Klick auf einen Seitenreiter ergänzt dort diese Filter.",
                "Ctrl+click a page tab to add these filters to that page.",
            ));
            if let Some(i) = selected {
                self.transfer_filters(i);
                return;
            }
            ui.separator();
        }
        ui.strong(tr("Lesezeichen", "Bookmarks"));
        ui.add(
            TextEdit::singleline(&mut self.bookmark_name)
                .desired_width(f32::INFINITY)
                .hint_text(tr("Name der Ansicht", "View name")),
        );
        if ui
            .button(tr("Filterauswahl speichern", "Save filter selection"))
            .clicked()
        {
            if let Err(e) = self.save_bookmark() {
                self.message(&e)
            }
        }
        let mut action = None;
        for (index, b) in self.book.pages[self.page].bookmarks.iter().enumerate() {
            ui.push_id(("bookmark", index), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .small_button("×")
                        .on_hover_text(tr("Löschen", "Delete"))
                        .clicked()
                    {
                        action = Some((index, true))
                    }
                    if ui
                        .link(&b.name)
                        .on_hover_text(tr("Seitenfilter wiederherstellen", "Restore page filters"))
                        .clicked()
                    {
                        action = Some((index, false))
                    }
                });
            });
        }
        if let Some((i, delete)) = action {
            if delete {
                self.mark();
                self.book.pages[self.page].bookmarks.remove(i);
            } else {
                self.apply_bookmark(i)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bookmarks_drillthrough_template_and_undo() {
        let mut app = Studio::new(None);
        app.book
            .add(import::parse("Sales", "Region;Value\nNorth;10\nSouth;20").unwrap());
        app.book.pages.push(Page {
            name: "Detail".into(),
            ..Default::default()
        });
        let f = Filter {
            term: "North".into(),
            ..Default::default()
        };
        app.book.pages[0].filters.push(f.clone());
        app.bookmark_name = "Selection".into();
        app.save_bookmark().unwrap();
        app.bookmark_name = "selection".into();
        assert!(app.save_bookmark().is_err());
        app.book.pages[0].filters.clear();
        let bytes = workspace::encode(&app.book, "").unwrap();
        app.book = serde_json::from_slice(&bytes).unwrap();
        app.apply_bookmark(0);
        assert_eq!(app.book.pages[0].filters, [f]);
        app.transfer_filters(1);
        assert_eq!(app.book.masks(1)[0], [true, false]);
        app.switch_page(0);
        app.transfer_filters(1);
        assert_eq!(app.book.pages[1].filters.len(), 1);
        app.undo(false);
        assert!(app.book.pages[1].filters.is_empty());
        assert!(app.sharing_copy(0).unwrap().pages[0].bookmarks.is_empty());
        app.book.pages[0].bookmarks[0].filters[0].col = 10;
        assert!(app.book.validate().is_err());
        app.book.delete_table(0);
        assert!(app.book.pages[0].bookmarks.is_empty());
        app.book.validate().unwrap();
    }
}
