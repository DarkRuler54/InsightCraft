use crate::Kind;
use eframe::egui::*;
pub const INK: Color32 = Color32::from_rgb(35, 42, 45);
pub const DIM: Color32 = Color32::from_rgb(86, 96, 103);
pub const LINE: Color32 = Color32::from_rgb(217, 222, 224);
pub const SOFT: Color32 = Color32::from_rgb(245, 247, 247);
pub const TEAL: Color32 = Color32::from_rgb(0, 107, 99);
pub const PALE: Color32 = Color32::from_rgb(224, 242, 239);
pub const BLUE: Color32 = Color32::from_rgb(46, 111, 190);
pub const AMBER: Color32 = Color32::from_rgb(211, 141, 42);
pub const WHITE: Color32 = Color32::WHITE;
pub fn paper() -> Color32 {
    if crate::locale::dark() {
        Color32::from_rgb(30, 38, 47)
    } else {
        WHITE
    }
}
pub fn muted() -> Color32 {
    if crate::locale::dark() {
        Color32::from_rgb(172, 188, 198)
    } else {
        DIM
    }
}
pub fn ink() -> Color32 {
    if crate::locale::dark() {
        Color32::from_rgb(231, 238, 244)
    } else {
        INK
    }
}
pub fn edge_color() -> Color32 {
    if crate::locale::dark() {
        Color32::from_rgb(61, 76, 88)
    } else {
        LINE
    }
}
pub fn selected_column() -> Color32 {
    if crate::locale::dark() {
        Color32::from_rgb(27, 56, 63)
    } else {
        Color32::from_rgb(241, 249, 248)
    }
}
pub fn error_text() -> Color32 {
    if crate::locale::dark() {
        Color32::from_rgb(255, 153, 143)
    } else {
        Color32::from_rgb(170, 36, 37)
    }
}
pub fn tint() -> Color32 {
    if crate::locale::dark() {
        Color32::from_rgb(28, 74, 78)
    } else {
        PALE
    }
}
pub fn accent() -> Color32 {
    if crate::locale::dark() {
        Color32::from_rgb(87, 218, 191)
    } else {
        TEAL
    }
}
pub fn surface_color() -> Color32 {
    if crate::locale::dark() {
        Color32::from_rgb(23, 30, 38)
    } else {
        SOFT
    }
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w.max(0.), h.max(0.)))
}
pub fn fill(p: &Painter, r: Rect, c: Color32) {
    p.rect_filled(r, 0, c);
}
pub fn border(p: &Painter, r: Rect, radius: u8, c: Color32) {
    p.rect_stroke(r, radius, Stroke::new(1.0_f32, c), StrokeKind::Inside);
}
pub fn line(p: &Painter, a: Pos2, b: Pos2, c: Color32) {
    p.line_segment([a, b], (1., c));
}
pub fn txt(p: &Painter, at: Pos2, align: Align2, s: impl ToString, sz: f32, c: Color32) {
    p.text(at, align, s, FontId::proportional(sz), c);
}
pub fn bold(p: &Painter, at: Pos2, align: Align2, s: impl ToString, sz: f32, c: Color32) {
    let text = s.to_string();
    let font = FontId::new(sz, FontFamily::Name("sb".into()));
    if text.contains('\n') && align == Align2::CENTER_CENTER {
        let n = text.lines().count();
        for (i, line) in text.lines().enumerate() {
            p.text(
                at + vec2(0., (i as f32 - (n - 1) as f32 / 2.) * sz * 1.27),
                align,
                line,
                font.clone(),
                c,
            );
        }
    } else {
        p.text(at, align, text, font, c);
    }
}
pub fn glyph(p: &Painter, at: Pos2, ch: char, sz: f32, c: Color32) {
    p.text(
        at,
        Align2::CENTER_CENTER,
        ch,
        FontId::new(sz, FontFamily::Name("icon".into())),
        c,
    );
}
pub fn zone(ui: &Ui, r: Rect, key: impl std::hash::Hash) -> Response {
    ui.interact(r, ui.id().with(key), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
pub fn hit(ui: &Ui, r: Rect, key: impl std::hash::Hash) -> Response {
    let res = zone(ui, r, key);
    if res.hovered() {
        ui.painter().rect_filled(
            r,
            4,
            if crate::locale::dark() {
                Color32::from_white_alpha(20)
            } else {
                Color32::from_black_alpha(14)
            },
        );
    }
    res
}
pub fn ib(ui: &Ui, r: Rect, ch: char, tip: &str) -> bool {
    let res = hit(ui, r, (tip, r.min.x as i32, r.min.y as i32));
    glyph(ui.painter(), r.center(), ch, 15., ink());
    res.on_hover_text(tip).clicked()
}
pub fn child(ui: &mut Ui, r: Rect, name: &str) -> Ui {
    let mut u = ui.new_child(
        UiBuilder::new()
            .id_salt(name)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    u.set_clip_rect(r.intersect(ui.clip_rect()));
    u
}
pub fn primary(ui: &mut Ui, s: &str) -> bool {
    ui.add(
        Button::new(RichText::new(s).color(paper()))
            .fill(accent())
            .min_size(vec2(86., 29.)),
    )
    .clicked()
}
pub fn combo(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    items: &[impl AsRef<str>],
    i: &mut usize,
) -> bool {
    if items.is_empty() {
        return false;
    }
    let translated = crate::locale::options(Id::new(&id));
    let label = |n: usize| {
        translated
            .and_then(|items| items.get(n).copied())
            .unwrap_or_else(|| items[n].as_ref())
    };
    let prev = *i;
    *i = (*i).min(items.len() - 1);
    ComboBox::from_id_salt(id)
        .width(ui.available_width().max(42.))
        .truncate()
        .selected_text(label(*i))
        .show_ui(ui, |ui| {
            for j in 0..items.len() {
                ui.selectable_value(i, j, label(j));
            }
        });
    prev != *i
}
pub fn style(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into())
        .join("Fonts");
    for (name, file) in [
        ("ui", "segoeui.ttf"),
        ("sb", "seguisb.ttf"),
        ("icon", "segmdl2.ttf"),
    ] {
        let family = if name == "ui" {
            FontFamily::Proportional
        } else {
            FontFamily::Name(name.into())
        };
        let mut names = defs.families[&FontFamily::Proportional].clone();
        if let Ok(bytes) = std::fs::read(dir.join(file)) {
            defs.font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
            names.insert(0, name.into());
        }
        defs.families.insert(family, names);
    }
    ctx.set_fonts(defs);
    apply_theme(ctx, false);
}
pub fn apply_theme(ctx: &Context, dark: bool) {
    let mut s = Style {
        visuals: if dark {
            Visuals::dark()
        } else {
            Visuals::light()
        },
        ..Style::default()
    };
    s.visuals.override_text_color = Some(ink());
    s.visuals.error_fg_color = error_text();
    s.visuals.window_fill = paper();
    s.visuals.panel_fill = paper();
    s.visuals.extreme_bg_color = paper();
    s.visuals.selection.bg_fill = if dark {
        Color32::from_rgb(34, 93, 100)
    } else {
        Color32::from_rgb(160, 218, 210)
    };
    s.visuals.selection.stroke = Stroke::new(1.0_f32, accent());
    s.visuals.widgets.inactive.weak_bg_fill = surface_color();
    s.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, edge_color());
    s.visuals.widgets.hovered.weak_bg_fill = tint();
    s.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent());
    s.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, accent());
    s.visuals.widgets.active.weak_bg_fill = tint();
    s.visuals.hyperlink_color = accent();
    s.visuals.window_corner_radius = 8.into();
    s.spacing.item_spacing = vec2(7., 7.);
    s.spacing.button_padding = vec2(9., 4.);
    s.spacing.interact_size.y = 26.;
    s.spacing.window_margin = Margin::same(18);
    s.text_styles
        .insert(TextStyle::Body, FontId::proportional(14.));
    s.text_styles
        .insert(TextStyle::Button, FontId::proportional(14.));
    s.text_styles
        .insert(TextStyle::Small, FontId::proportional(12.));
    s.text_styles.insert(
        TextStyle::Heading,
        FontId::new(20., FontFamily::Name("sb".into())),
    );
    s.interaction.tooltip_delay = 0.48;
    ctx.set_style(s)
}
pub fn symbol(p: &Painter, kind: Kind, r: Rect) {
    let s = r.width().min(r.height()) / 24.;
    let o = r.center() - vec2(12., 12.) * s;
    let q = |x: f32, y: f32| o + vec2(x, y) * s;
    let b = |x: f32, y: f32, w: f32, h: f32, c| {
        p.rect_filled(Rect::from_min_size(q(x, y), vec2(w, h) * s), 1, c);
    };
    let dark = Color32::from_rgb(43, 75, 97);
    let blue = Color32::from_rgb(45, 133, 197);
    let light = Color32::from_rgb(111, 194, 225);
    let turquoise = Color32::from_rgb(18, 156, 147);
    let pal = [dark, blue, light, turquoise];
    match kind {
        Kind::Column | Kind::Bar => {
            for (i, v) in [10., 16., 7., 13.].into_iter().enumerate() {
                let x = 3. + i as f32 * 5.;
                if kind == Kind::Column {
                    b(x, 21. - v, 3.8, v, pal[i])
                } else {
                    b(3., x, v, 3.8, pal[i]);
                }
            }
            if kind == Kind::Bar {
                b(1., 2., 1., 20., muted())
            } else {
                b(2., 21., 20., 1., muted())
            }
        }
        Kind::Line | Kind::Area => {
            for (k, c) in [(0., blue), (6., turquoise)] {
                let pts = [
                    q(2., 13. + k),
                    q(8., 6. + k),
                    q(14., 10. + k),
                    q(22., 3. + k),
                ];
                if kind == Kind::Area {
                    for pair in pts.windows(2) {
                        p.add(Shape::convex_polygon(
                            vec![
                                pair[0],
                                pair[1],
                                pos2(pair[1].x, q(0., 22.).y),
                                pos2(pair[0].x, q(0., 22.).y),
                            ],
                            c.gamma_multiply(0.6),
                            Stroke::NONE,
                        ));
                    }
                }
                p.add(Shape::line(pts.to_vec(), (1.7 * s, c)));
            }
        }
        Kind::Pie | Kind::Ring => {
            for i in 0..3 {
                let arcs = [-1.57, 0.3, 1.9, 4.71];
                let mut pts = vec![q(12., 12.)];
                for j in 0..=17 {
                    let a = arcs[i] + (arcs[i + 1] - arcs[i]) * j as f32 / 17.;
                    pts.push(q(12., 12.) + Vec2::angled(a) * 10. * s);
                }
                p.add(Shape::convex_polygon(pts, pal[i + 1], (0.7, paper())));
            }
            if kind == Kind::Ring {
                p.circle_filled(q(12., 12.), 5.4 * s, paper());
            }
        }
        Kind::Treemap => {
            b(2., 3., 11., 18., blue);
            b(14., 3., 8., 8., turquoise);
            b(14., 12., 8., 9., light);
        }
        Kind::Funnel => {
            for (i, color) in pal.into_iter().enumerate() {
                b(
                    2. + i as f32 * 2.,
                    3. + i as f32 * 5.,
                    20. - 4. * i as f32,
                    3.8,
                    color,
                );
            }
        }
        Kind::Card => {
            border(p, Rect::from_min_max(q(1., 4.), q(23., 20.)), 2, blue);
            bold(p, q(12., 12.), Align2::CENTER_CENTER, "123", 10. * s, dark);
        }
        Kind::Table => {
            b(2., 3., 20., 5., blue);
            for i in 0..3 {
                for j in 0..3 {
                    b(
                        2. + i as f32 * 7.,
                        9. + j as f32 * 4.5,
                        6.,
                        3.7,
                        if j % 2 == 0 {
                            light
                        } else {
                            Color32::from_rgb(184, 216, 231)
                        },
                    );
                }
            }
        }
        Kind::Scatter => {
            for (i, (x, y)) in [
                (4., 17.),
                (8., 10.),
                (10., 15.),
                (15., 7.),
                (18., 12.),
                (20., 4.),
            ]
            .into_iter()
            .enumerate()
            {
                p.circle_filled(q(x, y), 2.3 * s, pal[i % 4]);
            }
        }
        Kind::Text => {
            border(p, Rect::from_min_max(q(2., 3.), q(22., 21.)), 1, muted());
            bold(p, q(12., 11.), Align2::CENTER_CENTER, "T", 17. * s, dark);
        }
    }
}
pub fn sheet(p: &Painter, at: Pos2, size: f32, k: usize) {
    let s = size / 56.;
    let o = at - vec2(28., 28.) * s;
    let q = |x: f32, y: f32| o + vec2(x, y) * s;
    let boxr = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(q(x, y), vec2(w, h) * s);
    let (c, d, l) = match k {
        0 => (
            Color32::from_rgb(25, 150, 99),
            Color32::from_rgb(0, 110, 73),
            Color32::from_rgb(212, 242, 226),
        ),
        1 => (
            Color32::from_rgb(51, 133, 207),
            Color32::from_rgb(35, 89, 160),
            Color32::from_rgb(213, 233, 249),
        ),
        2 => (
            Color32::from_rgb(139, 100, 193),
            Color32::from_rgb(100, 65, 161),
            Color32::from_rgb(233, 224, 251),
        ),
        _ => (
            Color32::from_rgb(223, 154, 35),
            Color32::from_rgb(174, 100, 15),
            Color32::from_rgb(255, 235, 187),
        ),
    };
    let rounded = |r: Rect, radius: f32, col| {
        p.rect_filled(r, (radius * s).round() as u8, col);
    };
    if k == 3 {
        rounded(boxr(4., 12., 22., 14.), 3., c);
        rounded(boxr(4., 17., 47., 30.), 3., c);
        rounded(boxr(9., 20., 38., 20.), 2., paper());
        rounded(boxr(5., 25., 47., 23.), 3., l);
        for i in 0..3 {
            rounded(
                boxr(
                    14. + 10. * i as f32,
                    37. - 4. * i as f32,
                    6.,
                    6. + 4. * i as f32,
                ),
                1.,
                [c, d, accent()][i],
            );
        }
        return;
    }
    rounded(boxr(12., 5., 37., 46.), 4., l);
    rounded(boxr(16., 6., 32., 41.), 3., c);
    if k == 2 {
        rounded(boxr(9., 10., 35., 41.), 3., d);
        rounded(boxr(12., 13., 29., 35.), 1., paper());
        rounded(boxr(19., 7., 15., 8.), 2., c);
        for j in 0..3 {
            rounded(boxr(16., 20. + j as f32 * 7., 18., 2.8), 1., l);
        }
        let a = q(26., 44.);
        let end = q(47., 21.);
        p.line_segment([a, end], (6. * s, c));
        p.line_segment([a + vec2(-1., 1.) * s, a - vec2(3., -3.) * s], (3. * s, d));
    } else {
        for i in 0..3 {
            for j in 0..4 {
                rounded(
                    boxr(20. + 8.5 * i as f32, 11. + 8.2 * j as f32, 7., 6.5),
                    0.,
                    if j == 0 { l } else { paper() },
                );
            }
        }
        rounded(boxr(4., 22., if k == 0 { 24. } else { 30. }, 23.), 3., d);
        if k == 0 {
            for i in 0..3 {
                rounded(
                    boxr(
                        9. + 5. * i as f32,
                        34. - i as f32 * 3.,
                        3.5,
                        5. + i as f32 * 3.,
                    ),
                    0.,
                    paper(),
                );
            }
        } else {
            bold(
                p,
                q(19., 33.),
                Align2::CENTER_CENTER,
                "CSV",
                11. * s,
                paper(),
            );
        }
    }
}
pub fn tiles(ui: &mut Ui, r: Rect) -> Option<usize> {
    let w = ((r.width() - 55.) / 4.).clamp(74., 140.);
    let h = (r.height() * 0.32).clamp(74., 138.);
    let mid = r.center();
    let small = w < 110. || h < 102.;
    let gap = if small { 8. } else { 13. };
    let y = mid.y - h / 2. + 5.;
    let p = ui.painter();
    bold(
        p,
        pos2(mid.x, y - if small { 46. } else { 68. }),
        Align2::CENTER_CENTER,
        crate::locale::tr("Daten zum Bericht hinzufügen", "Add data to your report"),
        if small { 19. } else { 25. },
        ink(),
    );
    txt(
        p,
        pos2(mid.x, y - if small { 22. } else { 36. }),
        Align2::CENTER_CENTER,
        crate::locale::tr(
            "Wählen Sie eine lokale Datenquelle aus.",
            "Choose a data source.",
        ),
        if small { 12. } else { 14. },
        muted(),
    );
    for (i, name) in [
        crate::locale::tr("Excel-\nArbeitsmappe", "Excel\nworkbook"),
        crate::locale::tr("Text oder\nCSV", "Text or\nCSV"),
        crate::locale::tr("Daten\neingeben", "Enter\ndata"),
        crate::locale::tr("Bericht\nöffnen", "Open\nreport"),
    ]
    .iter()
    .enumerate()
    {
        let b = rect(mid.x - 2. * w - 1.5 * gap + (w + gap) * i as f32, y, w, h);
        let res = zone(ui, b, ("tile", i));
        p.rect_filled(b.translate(vec2(0., 2.)), 7, Color32::from_black_alpha(10));
        p.rect_filled(b, 7, if res.hovered() { tint() } else { paper() });
        border(
            p,
            b,
            7,
            if res.hovered() {
                accent()
            } else {
                edge_color()
            },
        );
        sheet(
            p,
            pos2(b.center().x, y + h * 0.32),
            if small { h * 0.44 } else { 56. },
            i,
        );
        bold(
            p,
            pos2(b.center().x, y + h * 0.74),
            Align2::CENTER_CENTER,
            name,
            if small { 12. } else { 14. },
            ink(),
        );
        if res.clicked() {
            return Some(i);
        }
    }
    let b = Rect::from_center_size(
        pos2(mid.x, y + h + if small { 23. } else { 34. }),
        vec2(218., 26.),
    );
    let res = zone(ui, b, "more");
    bold(
        p,
        b.center(),
        Align2::CENTER_CENTER,
        crate::locale::tr("Weitere Datenquellen anzeigen", "Show more data sources"),
        14.,
        accent(),
    );
    if res.hovered() {
        line(
            p,
            b.left_bottom() + vec2(9., -3.),
            b.right_bottom() - vec2(9., 3.),
            accent(),
        );
    }
    if res.clicked() {
        return Some(4);
    }
    None
}

#[cfg(test)]
#[test]
fn table_and_error_text_are_legible_in_both_themes() {
    fn luminance(c: Color32) -> f32 {
        let c = Rgba::from(c);
        0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
    }
    let ctx = Context::default();
    for dark in [true, false] {
        crate::locale::set(false, dark, &ctx);
        for (text, background) in [
            (ink(), selected_column()),
            (ink(), tint()),
            (ink(), paper()),
            (paper(), accent()),
            (muted(), paper()),
            (error_text(), paper()),
        ] {
            let a = luminance(text);
            let b = luminance(background);
            let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            assert!(
                ratio >= 4.5,
                "dark={dark}, foreground {text:?} on {background:?} has contrast {ratio}"
            );
        }
    }
}
