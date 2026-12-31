//! Natural Earth 1:110m Land, public domain. Little-endian ring length and normalized (x,y) pairs.
//! https://www.naturalearthdata.com/downloads/110m-physical-vectors/110m-land/
use eframe::egui::{pos2, Color32, Painter, Rect, Stroke};

pub fn paint(p: &Painter, r: Rect, color: Color32) {
    let mut land = include_bytes!("land.bin").as_slice();
    let stroke = Stroke::new(1.0_f32, color);
    while let Some(len) = land.first_chunk::<2>() {
        let n = u16::from_le_bytes(*len) as usize;
        let ring = &land[2..2 + 4 * n];
        land = &land[2 + 4 * n..];
        let mut points = Vec::with_capacity(n);
        for xy in ring.as_chunks::<4>().0 {
            let at = pos2(
                r.left() + r.width() * u16::from_le_bytes([xy[0], xy[1]]) as f32 / 65535.,
                r.top() + r.height() * u16::from_le_bytes([xy[2], xy[3]]) as f32 / 65535.,
            );
            if points
                .last()
                .is_none_or(|last: &eframe::egui::Pos2| last.distance_sq(at) > 0.25)
            {
                points.push(at)
            }
        }
        if points.len() > 2 {
            for pair in points.windows(2) {
                p.line_segment([pair[0], pair[1]], stroke);
            }
            if points[0].distance_sq(*points.last().unwrap()) > 0.25 {
                p.line_segment([points[0], *points.last().unwrap()], stroke);
            }
        }
    }
}
