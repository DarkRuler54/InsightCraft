//! Use the same pre-tessellation shapes as the desktop. Glyphs become outlines,
//! so importing a report can never embed fonts, URLs or XML in an output.
use crate::*;
use std::fmt::Write as _;
use tiny_skia::{Path as Outline, PathBuilder, PathSegment as Seg, Pixmap, Transform};
use ttf_parser::Face;
pub struct Drawing {
    pub w: f32,
    pub h: f32,
    shapes: Vec<(Rect, Outline, Color32, f32)>,
}
pub struct Fonts(Vec<Vec<u8>>);
impl Fonts {
    pub fn load() -> Self {
        let dir =
            PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
        Self(
            [
                "segoeui.ttf",
                "seguisb.ttf",
                "segmdl2.ttf",
                "seguisym.ttf",
                "arial.ttf",
                "msyh.ttc",
                "msgothic.ttc",
            ]
            .iter()
            .map(|name| fs::read(dir.join(name)).unwrap_or_default())
            .collect(),
        )
    }
}
struct Pen<'a> {
    path: &'a mut PathBuilder,
    x: f32,
    y: f32,
    scale: f32,
}
impl ttf_parser::OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path
            .move_to(self.x + x * self.scale, self.y - y * self.scale);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path
            .line_to(self.x + x * self.scale, self.y - y * self.scale);
    }
    fn quad_to(&mut self, x: f32, y: f32, a: f32, b: f32) {
        self.path.quad_to(
            self.x + x * self.scale,
            self.y - y * self.scale,
            self.x + a * self.scale,
            self.y - b * self.scale,
        );
    }
    fn curve_to(&mut self, x: f32, y: f32, a: f32, b: f32, c: f32, d: f32) {
        self.path.cubic_to(
            self.x + x * self.scale,
            self.y - y * self.scale,
            self.x + a * self.scale,
            self.y - b * self.scale,
            self.x + c * self.scale,
            self.y - d * self.scale,
        );
    }
    fn close(&mut self) {
        self.path.close();
    }
}
fn skrect(r: Rect) -> Option<tiny_skia::Rect> {
    tiny_skia::Rect::from_ltrb(r.left(), r.top(), r.right(), r.bottom())
}
fn poly(points: &[Pos2], closed: bool) -> Option<Outline> {
    let mut path = PathBuilder::new();
    let a = points.first()?;
    path.move_to(a.x, a.y);
    for p in &points[1..] {
        path.line_to(p.x, p.y);
    }
    if closed {
        path.close();
    }
    path.finish()
}
impl Drawing {
    pub fn from_shapes(
        size: Vec2,
        shapes: Vec<epaint::ClippedShape>,
        fonts: &Fonts,
    ) -> Result<Self, String> {
        let mut scene = Self {
            w: size.x,
            h: size.y,
            shapes: vec![],
        };
        let faces = fonts
            .0
            .iter()
            .map(|f| Face::parse(f, 0).ok())
            .collect::<Vec<_>>();
        if !faces.iter().any(Option::is_some) {
            return Err("Windows fonts unavailable".into());
        }
        let page = Rect::from_min_size(Pos2::ZERO, size);
        for s in shapes {
            let clip = s.clip_rect.intersect(page);
            if clip.is_positive() {
                scene.add(s.shape, clip, &faces);
            }
        }
        Ok(scene)
    }
    fn put(&mut self, clip: Rect, path: Option<Outline>, color: Color32, stroke: f32) {
        if let Some(p) = path.filter(|_| color.a() > 0) {
            self.shapes.push((clip, p, color, stroke));
        }
    }
    fn add(&mut self, s: Shape, r: Rect, faces: &[Option<Face>]) {
        let (path, fill, stroke) = match s {
            Shape::Vec(v) => {
                for sh in v {
                    self.add(sh, r, faces);
                }
                return;
            }
            Shape::LineSegment { points, stroke } => {
                (poly(&points, false), Color32::TRANSPARENT, stroke)
            }
            Shape::Rect(o) => (skrect(o.rect).map(PathBuilder::from_rect), o.fill, o.stroke),
            Shape::Circle(o) => (
                PathBuilder::from_circle(o.center.x, o.center.y, o.radius),
                o.fill,
                o.stroke,
            ),
            Shape::Ellipse(o) => (
                skrect(Rect::from_center_size(o.center, o.radius * 2.))
                    .and_then(PathBuilder::from_oval),
                o.fill,
                o.stroke,
            ),
            Shape::Path(o) => {
                let color = match o.stroke.color {
                    epaint::ColorMode::Solid(c) => c,
                    _ => Color32::TRANSPARENT,
                };
                (
                    poly(&o.points, o.closed),
                    o.fill,
                    Stroke::new(o.stroke.width, color),
                )
            }
            Shape::Mesh(o) => {
                // A chart strip has paired inner/outer vertices. Paint the entire
                // contour once to avoid white antialias seams between triangles.
                if o.vertices.len() >= 4
                    && o.vertices.len() % 2 == 0
                    && o.indices.len() == 3 * (o.vertices.len() - 2)
                {
                    let v = &o.vertices;
                    let boundary = v
                        .iter()
                        .step_by(2)
                        .chain(v.iter().rev().step_by(2))
                        .map(|p| p.pos)
                        .collect::<Vec<_>>();
                    let mut color = v[0].color;
                    if color != v[1].color {
                        color = color.gamma_multiply(0.65);
                    }
                    self.put(r, poly(&boundary, true), color, 0.);
                    return;
                }
                for tri in o.indices.as_chunks::<3>().0 {
                    let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| o.vertices[i as usize]);
                    self.put(r, poly(&[a.pos, b.pos, c.pos], true), a.color, 0.);
                }
                return;
            }
            Shape::Text(t) => {
                for line in &t.galley.rows {
                    let mut path = PathBuilder::new();
                    let mut color = t.fallback_color;
                    for g in &line.glyphs {
                        if g.chr.is_whitespace() {
                            continue;
                        }
                        let f = &t.galley.job.sections[g.section_index as usize].format;
                        color =
                            t.override_text_color
                                .unwrap_or(if f.color == Color32::PLACEHOLDER {
                                    t.fallback_color
                                } else {
                                    f.color
                                });
                        let face = match &f.font_id.family {
                            FontFamily::Name(name) if &**name == "sb" => 1,
                            FontFamily::Name(name) if &**name == "icon" => 2,
                            _ => 0,
                        };
                        let glyph = [face, 0, 3, 4, 5, 6]
                            .iter()
                            .filter_map(|&i| faces[i].as_ref())
                            .find_map(|font| font.glyph_index(g.chr).map(|id| (font, id)));
                        if let Some((font, id)) = glyph {
                            let at = t.pos + g.pos.to_vec2();
                            let mut pen = Pen {
                                path: &mut path,
                                x: at.x,
                                y: at.y,
                                scale: f.font_id.size / font.units_per_em() as f32,
                            };
                            font.outline_glyph(id, &mut pen);
                        }
                    }
                    self.put(r, path.finish(), color, 0.);
                }
                return;
            }
            Shape::CubicBezier(o) => (poly(&o.flatten(Some(0.25)), o.closed), o.fill, Stroke::NONE),
            Shape::QuadraticBezier(o) => {
                (poly(&o.flatten(Some(0.25)), o.closed), o.fill, Stroke::NONE)
            }
            _ => return,
        };
        if fill.a() > 0 {
            self.put(r, path.clone(), fill, 0.);
        }
        if stroke.width > 0. {
            self.put(r, path, stroke.color, stroke.width);
        }
    }
    pub fn png(&self, width: u32) -> Result<Vec<u8>, String> {
        let scale = width as f32 / self.w;
        let height = (self.h * scale).round().max(1.) as u32;
        if width == 0 || u64::from(width) * u64::from(height) > 40_000_000 {
            return Err("Maximum 40 MP".into());
        }
        let mut pix = Pixmap::new(width, height).ok_or("Image size")?;
        pix.fill(tiny_skia::Color::WHITE);
        let transform = Transform::from_scale(scale, scale);
        let mut mask = tiny_skia::Mask::new(width, height).ok_or("Image mask")?;
        let mut previous = Rect::NOTHING;
        for (r, path, col, stroke) in &self.shapes {
            if *r != previous {
                mask.clear();
                if let Some(rect) = skrect(*r) {
                    mask.fill_path(
                        &PathBuilder::from_rect(rect),
                        tiny_skia::FillRule::Winding,
                        false,
                        transform,
                    );
                }
                previous = *r;
            }
            let mut paint = tiny_skia::Paint::default();
            let [red, g, b, a] = col.to_srgba_unmultiplied();
            paint.set_color_rgba8(red, g, b, a);
            if *stroke > 0. {
                let s = tiny_skia::Stroke {
                    width: *stroke,
                    ..Default::default()
                };
                pix.stroke_path(path, &paint, &s, transform, Some(&mask));
            } else {
                pix.fill_path(
                    path,
                    &paint,
                    tiny_skia::FillRule::Winding,
                    transform,
                    Some(&mask),
                );
            }
        }
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_raw(width, height, pix.take())
            .ok_or("Pixels")?
            .write_to(&mut bytes, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(bytes.into_inner())
    }
    pub fn pdf_opacities(&self) -> impl Iterator<Item = u8> + '_ {
        self.shapes
            .iter()
            .map(|(_, _, color, _)| color.a())
            .filter(|&a| a < 255)
    }
    pub fn vector(&self, svg: bool) -> Result<Vec<u8>, String> {
        let mut out = String::new();
        if svg {
            write!(out,r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,self.w,self.h,self.w,self.h).unwrap();
        } else {
            let k = 842. / self.w;
            writeln!(out, "{k:.6} 0 0 -{k:.6} 0 {:.4} cm", self.h * k).unwrap();
        }
        let mut clip = Rect::NOTHING;
        for (i, (r, path, color, stroke)) in self.shapes.iter().enumerate() {
            if out.len() > 96 << 20 {
                return Err("Page too complex".into());
            }
            if clip != *r {
                if clip != Rect::NOTHING {
                    out.push_str(if svg { "</g>" } else { "Q\n" });
                }
                clip = *r;
                if svg {
                    write!(out,r#"<clipPath id="c{i}"><rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}"/></clipPath><g clip-path="url(#c{i})">"#,r.left(),r.top(),r.width(),r.height()).unwrap();
                } else {
                    writeln!(
                        out,
                        "q {:.2} {:.2} {:.2} {:.2} re W n",
                        r.left(),
                        r.top(),
                        r.width(),
                        r.height()
                    )
                    .unwrap();
                }
            }
            let [a, b, c, alpha] = color.to_srgba_unmultiplied();
            let line = *stroke > 0.;
            if svg {
                let attr = if line { "fill=\"none\" stroke" } else { "fill" };
                write!(out,r##"<path {attr}="#{a:02x}{b:02x}{c:02x}" opacity="{:.3}" stroke-width="{stroke:.2}" d=""##,alpha as f32/255.).unwrap();
            } else {
                // Local state prevents a translucent chart layer from fading subsequent labels.
                if alpha < 255 {
                    write!(out, "q /A{alpha} gs ").unwrap();
                }
                write!(
                    out,
                    "{:.4} {:.4} {:.4} {} ",
                    a as f32 / 255.,
                    b as f32 / 255.,
                    c as f32 / 255.,
                    if line { "RG" } else { "rg" }
                )
                .unwrap();
                if line {
                    write!(out, "{stroke:.3} w ").unwrap();
                }
            }
            let mut last = tiny_skia::Point::from_xy(0., 0.);
            for s in path.segments() {
                let seg = match s {
                    Seg::QuadTo(ctrl, end) => Seg::CubicTo(
                        last + (ctrl - last) * tiny_skia::Point::from_xy(2. / 3., 2. / 3.),
                        end + (ctrl - end) * tiny_skia::Point::from_xy(2. / 3., 2. / 3.),
                        end,
                    ),
                    s => s,
                };
                match seg {
                    Seg::MoveTo(p) | Seg::LineTo(p) => {
                        let mv = matches!(seg, Seg::MoveTo(_));
                        last = p;
                        if svg {
                            write!(out, "{}{:.2} {:.2}", if mv { "M" } else { "L" }, p.x, p.y)
                                .unwrap();
                        } else {
                            write!(out, "{:.2} {:.2} {} ", p.x, p.y, if mv { "m" } else { "l" })
                                .unwrap();
                        }
                    }
                    Seg::CubicTo(p, q, d) => {
                        last = d;
                        write!(
                            out,
                            "{}{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}{}",
                            if svg { "C" } else { "" },
                            p.x,
                            p.y,
                            q.x,
                            q.y,
                            d.x,
                            d.y,
                            if svg { "" } else { " c " }
                        )
                        .unwrap();
                    }
                    Seg::Close => out.push_str(if svg { "Z" } else { "h " }),
                    _ => unreachable!(),
                }
            }
            out.push_str(if svg {
                "\"/>"
            } else if line {
                "S\n"
            } else {
                "f\n"
            });
            if !svg && alpha < 255 {
                out.push_str("Q\n");
            }
        }
        if clip != Rect::NOTHING {
            out.push_str(if svg { "</g>" } else { "Q\n" });
        }
        if svg {
            out.push_str("</svg>");
        }
        Ok(out.into_bytes())
    }
}
