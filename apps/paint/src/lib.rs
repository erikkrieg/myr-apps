pub mod color;
pub mod document;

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Square,
    Circle,
}
impl Shape {
    pub fn label(self) -> &'static str {
        match self {
            Self::Square => "Square",
            Self::Circle => "Circle",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Brush {
    size: usize,
    shape: Shape,
}
impl Default for Brush {
    fn default() -> Self {
        Self {
            size: 1,
            shape: Shape::Square,
        }
    }
}
impl Brush {
    pub fn new(size: usize, shape: Shape) -> Result<Self, &'static str> {
        if !(1..=64).contains(&size) {
            return Err("Brush size must be 1–64 cells");
        }
        Ok(Self { size, shape })
    }
    pub fn size(self) -> usize {
        self.size
    }
    pub fn shape(self) -> Shape {
        self.shape
    }
    pub fn footprint(self, center: Point, width: usize, height: usize) -> Vec<Point> {
        let mut points = Vec::new();
        // Even sizes place the extra cell to the right/below the cursor anchor.
        let offset = (self.size - 1) as isize / 2;
        let radius = if self.size.is_multiple_of(2) {
            self.size
        } else {
            (self.size - 1).max(1)
        } as isize;
        for row in 0..self.size {
            for col in 0..self.size {
                let dx = 2 * col as isize - (self.size - 1) as isize;
                let dy = 2 * row as isize - (self.size - 1) as isize;
                if self.shape == Shape::Circle && dx * dx + dy * dy > radius * radius {
                    continue;
                }
                let x = center.0 as isize + col as isize - offset;
                let y = center.1 as isize + row as isize - offset;
                if x >= 0 && y >= 0 && x < (width as isize) && y < (height as isize) {
                    points.push((x as usize, y as usize));
                }
            }
        }
        points
    }
}
struct Image {
    width: usize,
    height: usize,
    pixels: Vec<Pixel>,
}
enum Edit {
    Stroke(Stroke),
    Resize { before: Image, after: Image },
}

#[derive(Default)]
struct Stroke {
    changes: BTreeMap<usize, (Pixel, Pixel)>,
    last: Option<Point>,
    paint: Pixel,
    brush: Brush,
}
pub struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<Pixel>,
    stroke: Option<Stroke>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}
impl Canvas {
    pub const DIMENSIONS: std::ops::RangeInclusive<usize> = 1..=512;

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
        self.begin_brush(point, paint, Brush::default());
    }
    pub fn begin_brush(&mut self, point: Point, paint: Pixel, brush: Brush) {
        self.finish();
        if !self.contains(point) {
            return;
        }
        self.stroke = Some(Stroke {
            paint,
            brush,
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
            for center in line(start, end) {
                for (x, y) in stroke.brush.footprint(center, self.width, self.height) {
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
        }
        // Leaving the canvas breaks the segment, so re-entry cannot draw across it.
        stroke.last = point;
        self.stroke = Some(stroke);
    }
    pub fn finish(&mut self) {
        if let Some(mut stroke) = self.stroke.take() {
            stroke.changes.retain(|_, (before, after)| before != after);
            if !stroke.changes.is_empty() {
                self.undo.push(Edit::Stroke(stroke));
                self.redo.clear();
            }
        }
    }
    fn snapshot(&self) -> Image {
        Image {
            width: self.width,
            height: self.height,
            pixels: self.pixels.clone(),
        }
    }
    fn restore(&mut self, image: &Image) {
        self.width = image.width;
        self.height = image.height;
        self.pixels.clone_from(&image.pixels);
    }
    pub fn resize(&mut self, width: usize, height: usize) -> Result<(), &'static str> {
        if !Self::DIMENSIONS.contains(&width) || !Self::DIMENSIONS.contains(&height) {
            return Err("Canvas dimensions must each be 1–512 cells");
        }
        self.finish();
        if (width, height) == (self.width, self.height) {
            return Ok(());
        }
        let before = self.snapshot();
        let mut pixels = vec![None; width * height];
        for y in 0..height.min(self.height) {
            let cols = width.min(self.width);
            pixels[y * width..y * width + cols]
                .copy_from_slice(&self.pixels[y * self.width..y * self.width + cols]);
        }
        self.width = width;
        self.height = height;
        self.pixels = pixels;
        self.undo.push(Edit::Resize {
            before,
            after: self.snapshot(),
        });
        self.redo.clear();
        Ok(())
    }
    pub fn undo(&mut self) {
        self.finish();
        if let Some(edit) = self.undo.pop() {
            match &edit {
                Edit::Stroke(stroke) => {
                    for (&index, &(before, _)) in &stroke.changes {
                        self.pixels[index] = before;
                    }
                }
                Edit::Resize { before, .. } => self.restore(before),
            }
            self.redo.push(edit);
        }
    }
    pub fn redo(&mut self) {
        self.finish();
        if let Some(edit) = self.redo.pop() {
            match &edit {
                Edit::Stroke(stroke) => {
                    for (&index, &(_, after)) in &stroke.changes {
                        self.pixels[index] = after;
                    }
                }
                Edit::Resize { after, .. } => self.restore(after),
            }
            self.undo.push(edit);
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

#[cfg(test)]
mod expanded_tests {
    use super::*;
    #[test]
    fn brush_shape_size_clipping_and_stroke_history() {
        let circle = Brush::new(3, Shape::Circle).unwrap();
        assert_eq!(
            circle.footprint((2, 2), 5, 5),
            vec![(2, 1), (1, 2), (2, 2), (3, 2), (2, 3)]
        );
        assert_eq!(
            Brush::new(2, Shape::Square)
                .unwrap()
                .footprint((0, 0), 3, 3),
            vec![(0, 0), (1, 0), (0, 1), (1, 1)]
        );
        assert_eq!(circle.footprint((0, 0), 5, 5), vec![(0, 0), (1, 0), (0, 1)]);
        let mut canvas = Canvas::new(5, 5);
        canvas.begin_brush((2, 2), Some([1, 2, 3]), circle);
        canvas.finish();
        assert_eq!(canvas.painted(), 5);
        canvas.undo();
        assert_eq!(canvas.painted(), 0);
        canvas.redo();
        assert_eq!(canvas.painted(), 5);
        assert!(Brush::new(0, Shape::Circle).is_err());
        assert!(Brush::new(65, Shape::Square).is_err());
    }
    #[test]
    fn resize_crop_expand_and_interleaved_strokes_undo_exactly() {
        let mut canvas = Canvas::new(3, 2);
        canvas.begin((2, 1), Some([9, 8, 7]));
        canvas.finish();
        canvas.resize(2, 1).unwrap();
        assert_eq!(canvas.pixels(), &[None, None]);
        canvas.begin((1, 0), Some([1, 2, 3]));
        canvas.finish();
        canvas.resize(4, 3).unwrap();
        assert_eq!(canvas.pixels()[1], Some([1, 2, 3]));
        assert_eq!(canvas.painted(), 1);
        canvas.undo();
        assert_eq!((canvas.width(), canvas.height()), (2, 1));
        canvas.undo();
        canvas.undo();
        assert_eq!((canvas.width(), canvas.height()), (3, 2));
        assert_eq!(canvas.pixels()[5], Some([9, 8, 7]));
        canvas.redo();
        assert_eq!(canvas.painted(), 0);
        assert!(canvas.resize(0, 1).is_err());
        assert!(canvas.resize(513, 1).is_err());
    }
}
