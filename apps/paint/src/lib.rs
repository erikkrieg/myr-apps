use std::collections::BTreeMap;

pub type Rgb = [u8; 3];
pub type Pixel = Option<Rgb>;
pub type Point = (usize, usize);
pub const COLORS: [(&str, Rgb); 8] = [
    ("Ink", [29, 36, 54]),
    ("Snow", [245, 241, 232]),
    ("Coral", [238, 100, 100]),
    ("Gold", [244, 196, 73]),
    ("Mint", [83, 195, 153]),
    ("Sky", [86, 169, 224]),
    ("Iris", [154, 124, 221]),
    ("Rose", [225, 136, 185]),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Pencil,
    Eraser,
}
impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pencil => "Pencil",
            Self::Eraser => "Eraser",
        }
    }
}
#[derive(Default)]
struct Stroke {
    changes: BTreeMap<usize, (Pixel, Pixel)>,
    last: Option<Point>,
    paint: Pixel,
}
pub struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<Pixel>,
    stroke: Option<Stroke>,
    undo: Vec<Stroke>,
    redo: Vec<Stroke>,
}
impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        assert!(width > 0 && height > 0);
        Self {
            width,
            height,
            pixels: vec![None; width * height],
            stroke: None,
            undo: vec![],
            redo: vec![],
        }
    }
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn pixels(&self) -> &[Pixel] {
        &self.pixels
    }
    pub fn undo_count(&self) -> usize {
        self.undo.len()
    }
    pub fn redo_count(&self) -> usize {
        self.redo.len()
    }
    pub fn drawing(&self) -> bool {
        self.stroke.is_some()
    }
    pub fn painted(&self) -> usize {
        self.pixels.iter().filter(|p| p.is_some()).count()
    }
    fn contains(&self, (x, y): Point) -> bool {
        x < self.width && y < self.height
    }
    pub fn begin(&mut self, point: Point, paint: Pixel) {
        self.finish();
        if !self.contains(point) {
            return;
        }
        self.stroke = Some(Stroke {
            paint,
            ..Default::default()
        });
        self.extend(Some(point));
    }
    pub fn extend(&mut self, point: Option<Point>) {
        let point = point.filter(|p| self.contains(*p));
        let Some(mut stroke) = self.stroke.take() else {
            return;
        };
        if let Some(end) = point {
            let start = stroke.last.unwrap_or(end);
            for (x, y) in line(start, end) {
                let index = y * self.width + x;
                let before = self.pixels[index];
                stroke
                    .changes
                    .entry(index)
                    .or_insert((before, stroke.paint))
                    .1 = stroke.paint;
                self.pixels[index] = stroke.paint;
            }
        }
        // Leaving the canvas breaks the segment, so re-entry cannot draw across it.
        stroke.last = point;
        self.stroke = Some(stroke);
    }
    pub fn finish(&mut self) {
        if let Some(mut stroke) = self.stroke.take() {
            stroke.changes.retain(|_, (before, after)| before != after);
            if !stroke.changes.is_empty() {
                self.undo.push(stroke);
                self.redo.clear();
            }
        }
    }
    pub fn undo(&mut self) {
        self.finish();
        if let Some(stroke) = self.undo.pop() {
            for (&index, &(before, _)) in &stroke.changes {
                self.pixels[index] = before;
            }
            self.redo.push(stroke);
        }
    }
    pub fn redo(&mut self) {
        self.finish();
        if let Some(stroke) = self.redo.pop() {
            for (&index, &(_, after)) in &stroke.changes {
                self.pixels[index] = after;
            }
            self.undo.push(stroke);
        }
    }
    pub fn demo() -> Self {
        let mut canvas = Self::new(48, 24);
        for y in 0..24 {
            for x in 0..48 {
                let paint = if (x as i32 - 36).pow(2) + (y as i32 - 5).pow(2) <= 12 {
                    COLORS[3].1
                } else if y >= 18 {
                    COLORS[4].1
                } else if y as i32 >= 18 - (12 - (x as i32 - 17).abs()).max(0) {
                    COLORS[6].1
                } else if y as i32 >= 18 - (8 - (x as i32 - 33).abs()).max(0) {
                    COLORS[0].1
                } else {
                    COLORS[5].1
                };
                canvas.pixels[y * 48 + x] = Some(paint);
            }
        }
        canvas
    }
}
fn line((x0, y0): Point, (x1, y1): Point) -> Vec<Point> {
    let (mut x, mut y) = (x0 as isize, y0 as isize);
    let (end_x, end_y) = (x1 as isize, y1 as isize);
    let dx = (end_x - x).abs();
    let dy = -(end_y - y).abs();
    let sx = if x < end_x { 1 } else { -1 };
    let sy = if y < end_y { 1 } else { -1 };
    let mut error = dx + dy;
    let mut points = Vec::new();
    loop {
        points.push((x as usize, y as usize));
        if x == end_x && y == end_y {
            break;
        }
        let twice = 2 * error;
        if twice >= dy {
            error += dy;
            x += sx;
        }
        if twice <= dx {
            error += dx;
            y += sy;
        }
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;
    const RED: Pixel = Some([255, 0, 0]);
    #[test]
    fn sparse_motion_interpolates_and_whole_stroke_undoes_once() {
        let mut c = Canvas::new(6, 3);
        c.begin((0, 0), RED);
        c.extend(Some((5, 2)));
        c.extend(Some((0, 0)));
        c.finish();
        let expected = [0, 1, 8, 9, 16, 17];
        assert_eq!(
            c.pixels
                .iter()
                .enumerate()
                .filter(|(_, p)| p.is_some())
                .map(|(i, _)| i)
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(c.undo_count(), 1);
        c.undo();
        assert_eq!(c.painted(), 0);
        c.redo();
        assert_eq!(c.painted(), 6);
    }
    #[test]
    fn erasing_and_repainting_preserve_original_values() {
        let mut c = Canvas::new(4, 1);
        c.begin((0, 0), RED);
        c.extend(Some((3, 0)));
        c.finish();
        c.begin((1, 0), None);
        c.extend(Some((2, 0)));
        c.finish();
        assert_eq!(c.pixels(), &[RED, None, None, RED]);
        c.undo();
        assert_eq!(c.pixels(), &[RED; 4]);
        c.redo();
        assert_eq!(c.pixels(), &[RED, None, None, RED]);
    }
    #[test]
    fn leaving_canvas_breaks_the_line_and_ignores_invalid_coordinates() {
        let mut c = Canvas::new(5, 1);
        c.begin((0, 0), RED);
        c.extend(None);
        c.extend(Some((4, 0)));
        c.extend(Some((999, 0)));
        c.finish();
        assert_eq!(c.pixels(), &[RED, None, None, None, RED]);
        c.begin((99, 0), RED);
        assert!(!c.drawing());
    }
    #[test]
    fn noops_preserve_redo_and_new_edits_replace_it() {
        let mut c = Canvas::new(3, 1);
        c.begin((0, 0), RED);
        c.finish();
        c.undo();
        c.begin((1, 0), None);
        c.finish();
        assert_eq!(c.undo_count(), 0);
        assert_eq!(c.redo_count(), 1);
        c.begin((2, 0), RED);
        c.finish();
        assert_eq!(c.redo_count(), 0);
    }
    #[test]
    fn interrupted_stroke_is_one_undoable_edit_and_orphan_motion_is_ignored() {
        let mut c = Canvas::new(5, 1);
        c.begin((0, 0), RED);
        c.extend(Some((2, 0)));
        c.finish();
        c.extend(Some((4, 0)));
        c.finish();
        assert_eq!(c.painted(), 3);
        assert_eq!(c.undo_count(), 1);
        c.undo();
        assert_eq!(c.painted(), 0);
    }
}
