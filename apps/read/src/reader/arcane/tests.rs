use super::*;
use crate::{
    document::{Document, Position},
    reader::tests::draw,
};
use myr::{
    Widget,
    event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    keys::Action,
    widget::{Event, Outcome},
};
use std::{sync::Arc, time::Duration};

#[test]
fn book_gaps_compact_without_losing_paragraphs_or_splitting_off_a_single_line() {
    let source = "One\n\nTwo\n\nThree\n\nFour  \nFive  \nSix  \nSeven";
    let mut reader = Reader::new(
        Arc::new(Document::parse(source, "Verse")),
        Position::default(),
    );
    assert!(reader.enable_book(true));
    reader.reflow(40, 4);
    assert_eq!(reader.page_text(0), "One\n\nTwo\n\nThree");
    assert_eq!(reader.page_text(1), "Four\nFive\nSix\nSeven");

    reader.reflow(40, 8);
    assert_eq!(reader.page_text(0), "One\n\nTwo\n\nThree\n\nFour\nFive");
    assert_eq!(reader.page_text(1).trim(), "Six\nSeven");

    reader.enable_book(false);
    reader.reflow(40, 4);
    assert_eq!(reader.page_text(0).trim(), "One\n\nTwo");
}

#[test]
fn a_small_window_keeps_the_last_reply_with_earlier_dialogue() {
    let source = "One\n\nTwo\n\nThree\n\nFour\n\nFive\n\nSix\n\nSeven\n\n---\n\nNext.";
    let mut reader = Reader::new(
        Arc::new(Document::parse(source, "Dialogue")),
        Position::default(),
    );
    assert!(reader.enable_book(true));
    reader.reflow(40, 9);
    assert_eq!(reader.page_count(), 3);
    assert_eq!(reader.page_text(0).trim(), "One\n\nTwo\n\nThree\n\nFour");
    assert_eq!(reader.page_text(1).trim(), "Five\n\nSix\n\nSeven");
    assert_eq!(reader.page_text(2).trim(), "Next.");
    reader.reflow(40, 12);
    assert_eq!(reader.page_count(), 2);
    assert!(reader.page_text(0).trim().ends_with("Six\n\nSeven"));
}

#[test]
fn links_and_margin_clicks_follow_the_spread_across_resizes() {
    let source = (1..=48)
        .map(|i| format!("[Rune {i}]({i}.md)\n\n"))
        .collect::<String>();
    let mut reader = Reader::new(
        Arc::new(Document::parse(&source, "Runes")),
        Position::default(),
    );
    assert!(reader.enable_book(true));
    assert!(draw(&mut reader, 110, 23, true).contains("pages 1–2"));
    let (id, hit) = *reader.hits.iter().find(|(_, area)| area.x > 55).unwrap();
    let click = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: hit.x + hit.width / 2,
        row: hit.y,
        modifiers: KeyModifiers::NONE,
    });
    let Outcome::Message(link) = reader.event(click, Instant::now()) else {
        panic!("right page missed")
    };
    assert_eq!(link, format!("{}.md", id + 1));
    assert!(
        reader
            .copy_text()
            .unwrap()
            .contains(&format!("Rune {}", id + 1))
    );
    draw(&mut reader, 60, 23, true);
    assert_eq!(reader.spread, 1);
    assert_eq!(reader.target(), Some(link.as_str()));
    draw(&mut reader, 110, 23, true);
    assert_eq!(reader.page, 0);
    let area = reader.area;
    reader.click_margin(area.right() - 1, area.y + 1);
    assert_eq!(reader.page, 2);
    reader.click_margin(area.left(), area.y + 1);
    assert_eq!(reader.page, 0);
    reader.turn(true, usize::MAX);
    assert!(reader.visible_pages().contains(&(reader.page_count() - 1)));
    assert_eq!(reader.page % 2, 0);
}

#[test]
fn gilding_keeps_a_narrow_paper_margin_into_the_fold() {
    // Gold rule and paper edge at reference columns in the original painting.
    for (x, gold, edge) in [
        (630., 877., 908.),
        (735., 886., 938.),
        (815., 886., 927.),
        (870., 879., 912.),
    ] {
        let unrolled = |v| {
            (900_u16..970)
                .find(|&row| plate::source_y(x, row.into()) >= v)
                .unwrap()
        };
        let margin = unrolled(edge) - unrolled(gold);
        assert!((20..=25).contains(&margin), "margin at x={x}: {margin}");
    }
}

#[test]
fn links_shorten_and_remain_clickable_on_both_sides_of_the_spine() {
    let spread = Spread::fit(Rect::new(0, 0, 192, 64), [6.4, 12.8], 92, Color::Reset);
    let mesh = curve::Mesh::new(spread);
    let sheet = curve::Section::new(&mesh, Rect::new(0, 0, 1536, 1024));
    let mut hits = vec![];
    for (link, side) in [-1., 1.].into_iter().enumerate() {
        let at = |distance: f32| {
            let u = 768. + side * distance;
            (0..1536).find(|&x| sheet.texel(x, 512).0 >= u).unwrap()
        };
        assert!(at(82.).abs_diff(at(121.)) < at(320.).abs_diff(at(359.)));

        let x = at(88.);
        let y = (0..1024).find(|&y| sheet.texel(x, y).1 >= 512.).unwrap();
        mesh.hits(link, 768. + side * 88. - 5., 496., 10., 32., &mut hits);
        let cell = ((x / 8) as u16, (y / 16) as u16).into();
        assert!(
            hits.iter()
                .any(|&(id, rect)| id == link && rect.contains(cell))
        );
    }
}

#[test]
fn independent_tile_updates_match_the_continuous_sheet() {
    let spread = Spread::fit(Rect::new(0, 0, 120, 40), [5., 10.], 92, Color::Reset);
    let mesh = curve::Mesh::new(spread);
    let (w, h) = (spread.width as u16, spread.height as u16);
    let ink = Image::from_fn(w.into(), h.into(), |x, y| [x as u8, y as u8, (x ^ y) as u8]).unwrap();
    let whole = curve::Section::new(&mesh, Rect::new(0, 0, w, h)).project_image(&ink);
    for rect in [
        Rect::new(w / 2 - 30, 0, 60, h),
        Rect::new(1, h / 2, w - 1, h / 2),
    ] {
        let part = curve::Section::new(&mesh, rect);
        let source = Tile::crop(&ink, part.source);
        let actual = part.project(source.pixels(), part.source.width.into());
        assert_eq!(actual.pixels(), Tile::crop(&whole, rect).pixels());
    }
}

#[test]
fn the_whole_link_follows_the_printed_curve_on_one_or_two_pages() {
    for width in [76, 161] {
        let g = Spread::fit(Rect::new(3, 2, width, 60), [6., 12.], 92, Color::Reset);
        let (w, h) = (g.width as u16, g.height as u16);
        let baseline = (g.top() + 4.5 * g.leading()).round() as u16;
        let flat = Image::from_fn(w.into(), h.into(), |_, y| {
            if y == u32::from(baseline) {
                [255; 3]
            } else {
                [0; 3]
            }
        })
        .unwrap();
        let mesh = curve::Mesh::new(g);
        let print =
            curve::Section::new(&mesh, Rect::new(0, 0, w, h)).project(flat.pixels(), w as usize);
        for leaf in 0..g.leaves {
            let center = g.center(leaf) as f32;
            let half = g.leaf_width() as f32 * 0.38;
            let mut hits = vec![];
            mesh.hits(
                leaf,
                center - half,
                f32::from(baseline) - g.leading() / 2.,
                2. * half,
                g.leading(),
                &mut hits,
            );
            let [left, middle, right] = [-0.94, 0., 0.94].map(|fraction| {
                let x = (center + fraction * half) as usize;
                let y = print
                    .pixels()
                    .chunks_exact(w as usize)
                    .position(|row| row[x][0] >= 127)
                    .expect("visible baseline");
                let col = g.area.x + (x * g.area.width as usize / w as usize) as u16;
                let row = g.area.y + (y * g.area.height as usize / h as usize) as u16;
                assert!(
                    hits.iter()
                        .any(|&(id, hit)| id == leaf && hit.contains((col, row).into()))
                );
                y
            });
            assert!(left > middle && right > middle);
        }
    }
}

#[test]
fn arcane_uses_text_for_glyphs_outside_the_embedded_fonts() {
    let mut reader = Reader::new(
        Arc::new(Document::parse("# 星と月", "test")),
        Position::default(),
    );
    assert!(!reader.enable_book(true));
    let plain = draw(&mut reader, 80, 20, true);
    assert!(plain.contains("星と月") && plain.contains("book fonts"));
    reader.enable_book(false);
    assert!(!draw(&mut reader, 80, 20, true).contains("book fonts"));
}

#[test]
fn only_the_links_pulse_as_focus_moves_between_them() {
    let source = "[The drowned tower](#tower)\n\nBetween the stars.\n\n[The letter](letter.md)";
    let mut reader = Reader::new(
        Arc::new(Document::parse(source, "Runes")),
        Position::default(),
    );
    assert!(reader.enable_book(true));
    draw(&mut reader, 120, 34, true);
    let mut book = reader.book.take().unwrap();
    let spread = book.paper.as_ref().unwrap().0.spread;
    let start = book.light_frame.unwrap();
    let first: Vec<_> = book.tiles.iter().map(|t| t.image.clone()).collect();
    let changed = |book: &Book, link: usize| {
        // A tile can hold strokes from both links at the same time.
        let bounds = book.printed.as_ref().unwrap().lights[link].bounds;
        book.tiles.iter().zip(&first).any(|(tile, initial)| {
            let width = tile.image.size()[0] as usize;
            tile.lights.contains(&link)
                && tile
                    .image
                    .pixels()
                    .iter()
                    .zip(initial.pixels())
                    .enumerate()
                    .any(|(i, (a, b))| {
                        let (u, v) = tile.section.texel(i % width, i / width);
                        a != b && bounds.contains((u.round() as u16, v.round() as u16).into())
                    })
        })
    };
    let due = book.next_frame().unwrap();
    book.paint(&reader, spread, reader.selected, due);
    assert!(changed(&book, 0));
    assert!(!changed(&book, 1));
    book.paint(
        &reader,
        spread,
        reader.selected,
        start + Duration::from_millis(700),
    );
    assert!(changed(&book, 1));
    assert!(
        book.tiles
            .iter()
            .zip(&first)
            .all(|(tile, initial)| !tile.lights.is_empty() || tile.image == *initial)
    );

    let active = |book: &Book| {
        let lights = &book.printed.as_ref().unwrap().lights;
        lights.iter().map(glow::Glow::focused).collect::<Vec<_>>()
    };
    let printed = book.printed.as_ref().unwrap().image.clone();
    assert_eq!(active(&book), [true, false]);
    reader.move_link(Action::Right);
    book.paint(
        &reader,
        spread,
        reader.selected,
        start + Duration::from_secs(1),
    );
    assert_eq!(active(&book), [false, true]);
    let after = book.printed.as_ref().unwrap();
    assert!(printed == after.image);
    assert!(book.motion.is_none());
}

#[test]
fn proportional_cells_keep_their_rules_and_link_columns_aligned() {
    let doc = Document::parse(
        "| Name | Chapter |\n| --- | --- |\n| WWWWWW | [Wide](one.md) |\n| iiiiii | [Narrow](two.md) |\n| `inline` | [Code](three.md) |",
        "Guide",
    );
    let mut reader = Reader::new(Arc::new(doc), Position::default());
    assert!(reader.enable_book(true));
    reader.reflow(42, 12);
    let layout = reader.layout.as_ref().unwrap();
    let mut links = vec![];
    let mut rules = vec![];
    for line in &layout.pages[0] {
        for (x, part) in line.positioned_text(&reader.document, measure) {
            let end = x as f32 + part.iter().map(measure).sum::<f32>();
            assert!(end <= 42.);
            let Some(first) = part.first() else { continue };
            if first.link.is_some() {
                links.push(x);
            }
            if let Some(divider) = first.text.chars().position(|c| matches!(c, '│' | '┼')) {
                rules.push(x + divider);
            }
        }
    }
    assert_eq!(rules.len(), 5);
    assert!(rules.iter().all(|&x| x == rules[0]));
    assert_eq!(links, [rules[0] + 2; 3]);
}

#[test]
fn examples_move_together_and_wrap_without_inserting_text_into_the_source() {
    let statement = "    use myr::{PaneSpec, ResolvedScreen};";
    let source =
        format!("One  \nTwo  \nThree  \nFour  \nFive  \nSix\n\n```rust\n{statement}\nnext();\n```");
    let mut reader = Reader::new(
        Arc::new(Document::parse(&source, "Rust")),
        Position::default(),
    );
    assert!(reader.enable_book(true));
    reader.reflow(29, 8);
    let layout = reader.layout.as_ref().unwrap();
    let example = &layout.pages[1];
    let text = |line: &crate::document::Line| {
        line.glyphs(&reader.document)
            .map(|g| g.text.as_str())
            .collect::<String>()
    };
    assert_eq!(text(&example[1]), "ResolvedScreen};");
    assert_eq!(example[1].hanging_indent, 6);
    assert_eq!(text(&example[0]) + &text(&example[1]), statement);
    assert_eq!(text(&example[2]), "next();");
    assert_eq!(example[2].hanging_indent, 0);
}

#[test]
fn syntax_colors_keep_each_code_column_in_place() {
    let spread = Spread::fit(Rect::new(0, 0, 161, 58), [19., 37.], 92, Color::Reset);
    let mesh = curve::Mesh::new(spread);
    let paper = Canvas::new(spread.width as u32, spread.height as u32, [240, 218, 189]).unwrap();
    for (language, code) in [
        ("sh", "cargo new hello-myr"),
        ("toml", "default-features = false"),
        (
            "toml",
            r#"git = "https://example.org/long/path/to/a/library.git""#,
        ),
        ("rust", "    let value = Some(42);"),
    ] {
        let source = format!("```{language}\n{code}\n```");
        let mut reader = Reader::new(
            Arc::new(Document::parse(&source, "Code")),
            Position::default(),
        );
        assert!(reader.enable_book(true));
        reader.reflow(spread.columns, spread.rows);
        let print = print::compose(&reader, &mesh, &paper, None);
        let unit = spread.unit();
        let left = spread.center(0) as f32 - spread.measure() / 2.;
        let has_ink = |col: usize| {
            let x = left + col as f32 * unit;
            let start = (x + unit * 0.16).ceil() as usize;
            let end = (x + unit * 0.84) as usize;
            let top = spread.top() as usize;
            print
                .image
                .pixels()
                .chunks_exact(spread.width as usize)
                .skip(top)
                .take(spread.leading() as usize)
                .any(|row| row[start..end].iter().any(|pixel| pixel[1] < 150))
        };
        for (col, c) in code.chars().chain([' ', ' ']).enumerate() {
            assert_eq!(has_ink(col), c != ' ', "{language} column {col} of {code}");
        }
    }
}

#[test]
fn focused_ink_and_its_halo_pulse_together_without_covering_other_text() {
    let paper = Canvas::new(116, 70, [230, 203, 165]).unwrap();
    let mut page = paper.clone();
    let ink = [20, 92]
        .into_iter()
        .flat_map(|x| (x..x + 3).flat_map(|x| (28..44).map(move |y| (x, y, 1.))))
        .collect::<Vec<_>>();
    page.set(24, 40, plate::INK);
    let mut light = glow::Glow::print(&mut page, true, &ink);
    light.illuminate(&page, &paper, 40.);
    let render = |time| {
        let mut frame = page.clone();
        light.paint(&mut frame, Rect::new(0, 0, 116, 70), time);
        frame
    };
    for time in [0., 0.4, 0.8, 1.6, 2.4] {
        let frame = render(time);
        assert_eq!(frame.pixel(21, 35), frame.pixel(93, 35));
        assert_eq!(frame.pixel(25, 35), frame.pixel(97, 35));
        assert_eq!(frame.pixel(24, 40), Some(plate::INK));
        assert_eq!(frame.pixel(57, 35), paper.pixel(57, 35));
    }
    let bright = render(0.8);
    let dim = render(2.4);
    for x in [21, 25] {
        assert!(bright.pixel(x, 35).unwrap()[2] > dim.pixel(x, 35).unwrap()[2]);
    }
    assert!(dim.pixel(25, 35).unwrap()[2] > paper.pixel(25, 35).unwrap()[2]);
}

#[test]
fn focused_glow_stays_on_the_letters_throughout_the_pulse() {
    let paper = Canvas::new(100, 60, [235, 212, 175]).unwrap();
    let mut page = paper.clone();
    let ink = [(18, 32, 1.), (48, 32, 1.), (78, 32, 1.)];
    let mut light = glow::Glow::print(&mut page, true, &ink);
    light.illuminate(&page, &paper, 40.);
    let frame = |time| {
        let mut canvas = page.clone();
        light.paint(&mut canvas, Rect::new(0, 0, 100, 60), time);
        canvas
    };
    let peak = frame(0.8);
    for tick in 0..64 {
        let current = frame(tick as f32 * 0.05);
        for (index, &pixel) in current.pixels().iter().enumerate() {
            if pixel != page.pixels()[index] {
                assert_ne!(peak.pixels()[index], page.pixels()[index]);
            }
        }
    }
}

#[test]
fn a_playing_illustration_reprojects_just_its_own_tiles_and_restores_the_poster() {
    let doc = Document::parse(
        "# Sky\n\n![Two galaxies](sky.gif)\n\nCount the stars.",
        "Sky",
    );
    let mut reader = Reader::new(Arc::new(doc), Position::default());
    reader.pictures =
        crate::pictures::Pictures::with_sample_animation(Target::Inline("sky.gif".into()), 0);
    assert!(reader.enable_book(true));
    draw(&mut reader, 120, 32, true);
    let book = reader.book.as_ref().unwrap();
    let poster: Vec<_> = book.tiles.iter().map(|tile| tile.image.clone()).collect();
    assert!(book.next_frame().is_none());
    let now = Instant::now();
    assert!(reader.pictures.tick(now).unwrap());
    paint_at(&mut reader, now);
    let book = reader.book.as_ref().unwrap();
    let print = book.printed.as_ref().unwrap();
    assert_eq!(print.illustrations.len(), 1);
    let mut updated = 0;
    for (tile, still) in book.tiles.iter().zip(&poster) {
        if tile.image != *still {
            assert!(print.illustrations[0].changed_in(tile.section.source));
            assert!(
                tile.image
                    .pixels()
                    .iter()
                    .any(|&[r, g, b]| r > 200 && g == 0 && b == 0)
            );
            updated += 1;
        } else {
            assert!(std::ptr::eq(tile.image.pixels(), still.pixels()));
        }
    }
    assert!(updated > 0 && updated < poster.len() / 2);
    reader.pictures.stop();
    paint_at(&mut reader, now);
    assert!(
        reader
            .book
            .as_ref()
            .unwrap()
            .tiles
            .iter()
            .zip(&poster)
            .all(|(tile, still)| tile.image == *still)
    );
}

#[test]
fn an_opened_picture_stays_off_the_curved_paper() {
    let doc = Document::picture(std::path::Path::new("map.png"), 1234);
    let mut reader = Reader::new(Arc::new(doc), Position::default());
    reader.pictures = crate::pictures::Pictures::with_sample_image();
    assert!(reader.enable_book(true));
    // A 600 × 400 picture fills 99 × 33 cells in the widest pane.
    for (width, height, left, top) in [(120, 34, 10, 0), (76, 34, 0, 4), (36, 17, 0, 1)] {
        let screen = draw(&mut reader, width, height, true);
        let title = screen.lines().nth(top).unwrap();
        assert_eq!(title.find("Image preview"), Some(left));
        assert!(screen.contains("map.png"));
        assert!(screen.ends_with("PNG · 600 × 400"));
        if width == 36 {
            assert!(screen.ends_with("page 1 / 1\nPNG · 600 × 400"));
            assert!(reader.area.bottom() <= 15);
        }
        let book = reader.book.as_ref().unwrap();
        let (_, paper) = book.paper.as_ref().unwrap();
        let print = book.printed.as_ref().unwrap();
        assert!(print.image.pixels() == paper.pixels());
        assert!(book.next_frame().is_none());
    }
}

#[test]
fn pages_without_links_are_still() {
    let mut reader = Reader::new(
        Arc::new(Document::parse("A quiet room.", "Runes")),
        Position::default(),
    );
    assert!(reader.enable_book(true));
    draw(&mut reader, 110, 28, true);
    assert!(reader.book.unwrap().next_frame().is_none());
}

fn paint_at(reader: &mut Reader, now: Instant) {
    let mut book = reader.book.take().unwrap();
    let spread = book.paper.as_ref().unwrap().0.spread;
    book.paint(reader, spread, reader.selected, now);
    reader.book = Some(book);
}

#[test]
fn turns_reuse_unmoved_tiles_and_can_reverse_in_flight() {
    let source = (0..90)
        .map(|i| format!("Verse {i}.\n\n"))
        .collect::<String>();
    let mut reader = Reader::new(
        Arc::new(Document::parse(&source, "Poems")),
        Position::default(),
    );
    assert!(reader.enable_book(true));
    draw(&mut reader, 120, 34, true);
    let book = reader.book.as_ref().unwrap();
    let spread = book.paper.as_ref().unwrap().0.spread;
    let start = Instant::now() + Duration::from_secs(1);
    let paint = |reader: &mut Reader, ms| paint_at(reader, start + Duration::from_millis(ms));
    let original: Vec<_> = book.tiles.iter().map(|tile| tile.image.clone()).collect();
    reader.turn(true, 1);
    paint(&mut reader, 0);
    paint(&mut reader, 80);
    let book = reader.book.as_ref().unwrap();
    let reused = book
        .tiles
        .iter()
        .zip(&original)
        .filter(|(tile, image)| std::ptr::eq(tile.image.pixels(), image.pixels()))
        .count();
    assert!((original.len() / 2..original.len()).contains(&reused));
    let stack = book.tiles.last().unwrap();
    assert_eq!(stack.area.width, spread.area.width);
    assert!(stack.image == *original.last().unwrap());

    reader.turn(false, 1);
    paint(&mut reader, 110);
    paint(&mut reader, 200);
    let book = reader.book.as_ref().unwrap();
    assert!(book.motion.is_none());
    assert!(book.tiles.iter().map(|tile| &tile.image).eq(&original));

    reader.turn(true, 1);
    paint(&mut reader, 250);
    paint(&mut reader, 340);
    reader.turn(true, 1);
    paint(&mut reader, 365);
    paint(&mut reader, 600);
    let book = reader.book.as_ref().unwrap();
    let print = book.printed.as_ref().unwrap();
    assert!(book.motion.is_none());
    assert_eq!(print.page, spread.leaves);
    assert!(
        book.tiles
            .iter()
            .map(|t| &t.image)
            .eq(tiles(&print.image, &curve::Mesh::new(spread))
                .iter()
                .map(|t| &t.image))
    );
}

#[test]
fn held_page_keys_wait_for_each_leaf_without_queueing_more_turns() {
    let source = (0..150)
        .map(|i| format!("[Verse {i}]({i}.md)\n\n"))
        .collect::<String>();
    for (width, leaves) in [(76, 1), (120, 2)] {
        let mut reader = Reader::new(
            Arc::new(Document::parse(&source, "Poems")),
            Position::default(),
        );
        assert!(reader.enable_book(true));
        draw(&mut reader, width, 34, true);
        assert_eq!(reader.spread, leaves);
        let mut now = Instant::now();
        for (forward, index) in [(true, 1), (true, 2), (true, 3), (false, 2), (false, 1)] {
            reader.turn(forward, 1);
            assert_eq!(reader.page, index * leaves);
            let target = (reader.anchor, reader.selected);
            for ms in [0, 40, 110, 280] {
                for _ in 0..8 {
                    reader.turn(forward, 1);
                }
                paint_at(&mut reader, now + Duration::from_millis(ms));
                assert_eq!(reader.page, index * leaves);
                assert_eq!((reader.anchor, reader.selected), target);
            }
            paint_at(&mut reader, now + Duration::from_millis(350));
            let book = reader.book.as_ref().unwrap();
            assert!(book.motion.is_none());
            assert_eq!(book.printed.as_ref().unwrap().page, index * leaves);
            now += Duration::from_secs(1);
        }
    }
}

#[test]
fn page_keys_cannot_retarget_a_link_jump_to_an_intermediate_spread() {
    let source = "A line of verse.\n\n".repeat(150);
    let doc = Arc::new(Document::parse(&source, "Poems"));
    let mut reader = Reader::new(doc.clone(), Position::default());
    assert!(reader.enable_book(true));
    draw(&mut reader, 120, 34, true);
    let target = reader.layout.as_ref().unwrap().page_start(6);
    let mut linked = Reader::new(doc, target);
    let mut book = reader.book.take().unwrap();
    book.follow(true);
    linked.book = Some(book);
    draw(&mut linked, 120, 34, true);
    assert_eq!(linked.page, 6);
    linked.turn(false, 1);
    assert_eq!(linked.page, 6);
    paint_at(&mut linked, Instant::now() + Duration::from_secs(1));
    linked.turn(false, 1);
    assert_eq!(linked.page, 4);
}

#[test]
fn turns_preserve_ink_scale_and_file_changes_only_blend_the_two_prints() {
    let g = Spread::fit(Rect::new(0, 0, 120, 32), [4., 8.], 92, Color::Reset);
    let [w, h] = [g.width as u32, g.height as u32];
    let paper = Canvas::new(w, h, [234, 210, 165]).unwrap();
    let print = |page: usize| Print {
        image: Image::from_fn(w, h, |x, y| {
            if (x + page as u32) % 21 < 4 && y % 15 < 7 {
                [39, 22, 14]
            } else {
                [234, 210, 165]
            }
        })
        .unwrap(),
        page,
        selected: None,
        hits: vec![],
        lights: vec![],
        illustrations: vec![],
    };
    let now = Instant::now();
    let mut turn = motion::Transition::new(motion::Kind::Turn, print(0));
    let next = print(2);
    let area = Rect::new(0, 0, w as u16, h as u16);
    let start = turn.frame(&next, g, &paper, now).unwrap().paint(area);
    let mid = turn
        .frame(&next, g, &paper, now + Duration::from_millis(75))
        .unwrap()
        .paint(area);
    assert_eq!(mid.size(), [w, h]);
    let mut strokes = 0;
    for (y, (a, b)) in start
        .pixels()
        .chunks_exact(w as usize)
        .zip(mid.pixels().chunks_exact(w as usize))
        .enumerate()
    {
        assert_eq!(a[..w as usize / 3], b[..w as usize / 3]);
        // Inspect the lifting side, well inside the moving edge. Any
        // horizontal resampling would shift the four-pixel ink strokes.
        if !(h as usize / 5..h as usize / 2).contains(&y) {
            continue;
        }
        let left = b.len() * 53 / 100;
        for (offset, pixel) in b[left..b.len() * 75 / 100].iter().enumerate() {
            let x = left + offset;
            let stroke = x % 21 < 4 && y % 15 < 7;
            assert_eq!(pixel[0] < 180, stroke, "moving ink at ({x},{y})");
            strokes += usize::from(stroke);
        }
    }
    assert!(strokes > 0);
    assert!(
        turn.frame(&next, g, &paper, now + Duration::from_millis(335))
            .is_none()
    );
    let mut leap = motion::Transition::new(motion::Kind::Leap, print(2));
    assert!(leap.frame(&next, g, &paper, now).is_none());
    let mut prior = print(0);
    prior.page = next.page;
    let before = prior.image.clone();
    let mut fade = motion::Transition::new(motion::Kind::Fade, prior);
    fade.frame(&next, g, &paper, now);
    let mid = fade
        .frame(&next, g, &paper, now + Duration::from_millis(178))
        .unwrap()
        .paint(area)
        .into_image();
    assert!(mid != before && mid != next.image);
    for ((&a, &b), &pixel) in before
        .pixels()
        .iter()
        .zip(next.image.pixels())
        .zip(mid.pixels())
    {
        assert!(
            pixel
                .iter()
                .enumerate()
                .all(|(c, v)| (a[c].min(b[c])..=a[c].max(b[c])).contains(v))
        );
    }
    assert!(
        fade.frame(&next, g, &paper, now + Duration::from_millis(400))
            .is_none()
    );
}
