//! File menu anchored to the ribbon. A transparent input shield prevents click-through.
use crate::*;
use locale::tr;

fn file_entry(ui: &mut Ui, icon: char, name: &str, shortcut: &str) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 27.), Sense::click());
    let res = res.on_hover_cursor(CursorIcon::PointingHand);
    if res.hovered() || res.has_focus() {
        ui.painter().rect_filled(r, 5, tint());
    }
    let p = ui.painter();
    let c = r.left_center();
    glyph(p, c + vec2(16., 0.), icon, 15., accent());
    txt(p, c + vec2(34., 0.), Align2::LEFT_CENTER, name, 14., ink());
    txt(
        p,
        r.right_center() - vec2(9., 0.),
        Align2::RIGHT_CENTER,
        shortcut,
        12.,
        muted(),
    );
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    res.clicked()
}

impl Studio {
    pub fn open_backstage(&mut self) {
        self.dialog = Dialog::File;
        self.recent.clear();
        if self.screenshot.is_some() {
            return;
        }
        if let Some(items) = folder().ok().and_then(|dir| fs::read_dir(dir).ok()) {
            let mut list = items
                .flatten()
                .filter(|e| {
                    extension(&e.path(), "icraft") && e.file_type().is_ok_and(|f| f.is_file())
                })
                .map(|e| (e.metadata().ok().and_then(|m| m.modified().ok()), e.path()))
                .collect::<Vec<_>>();
            list.sort_by_key(|item| std::cmp::Reverse(item.0));
            self.recent.extend(list.into_iter().take(8).map(|p| p.1));
        }
    }

    pub fn backstage(&mut self, ctx: &Context) {
        let id = Id::new("ribbon_file_menu");
        let mut action = None;
        let mut open = None;
        let menu = Modal::new(id)
            .area(
                Area::new(id)
                    .order(Order::Foreground)
                    .default_size(vec2(346., ctx.screen_rect().height() - 88.))
                    .fixed_pos(pos2(2., 72.))
                    .movable(false)
                    .sense(Sense::hover())
                    .fade_in(false),
            )
            .frame(
                Frame::popup(&ctx.style())
                    .fill(paper())
                    .stroke(Stroke::new(1.0_f32, edge_color()))
                    .inner_margin(10),
            )
            .backdrop_color(Color32::TRANSPARENT)
            .show(ctx, |ui| {
                ui.set_width(324.);
                ui.spacing_mut().item_spacing.y = 1.;
                ScrollArea::vertical()
                    .id_salt("menu_body")
                    .auto_shrink([false, true])
                    .max_height((ctx.screen_rect().height() - 110.).max(200.))
                    .show(ui, |ui| {
                        for (n, group) in [
                            &[16, 13, 14, 15][..],
                            &[0, 43, 37, 38, 45],
                            &[11, 40, 12, 39, 30],
                            &[41, 29, 28],
                        ]
                        .iter()
                        .enumerate()
                        {
                            if n > 0 {
                                ui.add_space(3.);
                                ui.separator();
                                ui.add_space(3.);
                            }
                            for &a in *group {
                                let name = shell::actions()[a];
                                let shortcut = match a {
                                    16 => tr("Strg+N", "Ctrl+N"),
                                    13 => tr("Strg+O", "Ctrl+O"),
                                    14 => tr("Strg+S", "Ctrl+S"),
                                    15 => tr("Strg+Umschalt+S", "Ctrl+Shift+S"),
                                    28 => "F1",
                                    _ => "",
                                };
                                let icon = if a == 39 {
                                    '\u{e80a}'
                                } else {
                                    shell::GLYPHS[a]
                                };
                                if file_entry(ui, icon, name, shortcut) {
                                    action = Some(a);
                                }
                            }
                        }
                        ui.separator();
                        for (i, label) in [
                            tr(
                                "Druckstudio · PDF, SVG, PNG, PowerPoint",
                                "Print studio · PDF, SVG, PNG, PowerPoint",
                            ),
                            tr("Im Viewer ansehen", "Open in Viewer"),
                            tr("Vorversionen und Reparatur", "Version history and repair"),
                            tr("Lokale Aufträge und Diagnose", "Local jobs and diagnostics"),
                            tr(
                                "Migrationsprüfung und Datenadapter",
                                "Migration check and data adapters",
                            ),
                            tr(
                                "Einstieg und Offline-Handbuch",
                                "Getting started and offline guide",
                            ),
                        ]
                        .iter()
                        .enumerate()
                        {
                            let icon = [
                                '\u{e749}', '\u{e7b3}', '\u{e81c}', '\u{e823}', '\u{e8b7}',
                                '\u{e82d}',
                            ][i];
                            if file_entry(ui, icon, label, "") {
                                self.dialog = Dialog::None;
                                if i == 1 {
                                    self.start_viewer();
                                } else {
                                    self.local_tools.tab = i;
                                    self.local_tools.print.clear_preview();
                                    self.local_tools.text.clear();
                                    self.hub.cancel();
                                    self.hub.panel = workspace::Panel::LocalTools;
                                }
                            }
                        }
                        if !self.recent.is_empty() {
                            ui.separator();
                            ui.strong(tr("Zuletzt gespeichert", "Recently saved"));
                            for p in &self.recent {
                                let name = p.file_stem().unwrap_or_default().to_string_lossy();
                                if ui
                                    .add(Button::new(name.as_ref()).frame(false).truncate())
                                    .on_hover_text(name)
                                    .clicked()
                                {
                                    open = Some(p.clone());
                                }
                            }
                        }
                    });
            });
        if let Some(a) = action {
            self.act(a)
        } else if let Some(p) = open {
            self.request(Pending::Open(Some(p)))
        } else if menu.should_close()
            || ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::F)) && menu.is_top_modal
        {
            self.dialog = Dialog::None;
        }
    }
}
