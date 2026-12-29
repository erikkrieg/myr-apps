use super::*;
use crate::{
    document::{Document, Pagination, Position},
    library::Library,
    reader::Reader,
};
use myr::Widget;
use std::{fs, sync::Arc};

fn image() -> Picture {
    Picture {
        label: "PNG · 600 × 400".into(),
        animated: false,
        pixels: Image::from_fn(600, 400, |_, _| [20, 60, 80]),
    }
}

fn graphics() -> Pictures {
    Pictures {
        cell: Some([10., 20.]),
        ..Pictures::default()
    }
}

impl Pictures {
    pub(crate) fn with_sample_image() -> Self {
        let mut pictures = graphics();
        pictures.show(std::iter::once(&Target::Linked));
        assert!(pictures.receive(Target::Linked, Ok(image())));
        pictures
    }
}

#[test]
fn space_plays_only_the_focused_picture_and_enter_keeps_its_destination() {
    use myr::{
        keys::Action,
        widget::{Event, Outcome},
    };
    use std::time::Instant;

    let doc = Document::parse("![First](sky.gif)\n\n[![Second](sky.gif)](more.md)", "Sky");
    let mut reader = Reader::new(Arc::new(doc), Position::default());
    reader.pictures = graphics();
    reader.reflow(60, 60);
    let sky = Target::Inline("sky.gif".into());
    assert!(reader.pictures.receive(
        sky.clone(),
        Ok(Picture {
            animated: true,
            ..image()
        })
    ));
    reader.layout = None;
    let toggles = reader
        .bindings(crate::views::PAGE)
        .into_iter()
        .filter(|b| b.action == Action::Toggle)
        .count();
    assert_eq!(toggles, 1);
    reader.reflow(60, 60);
    assert_eq!(reader.play_hint(), Some("play"));
    assert!(reader.pictures.take_request().is_none());
    let now = Instant::now();
    let press = |r: &mut Reader, action| r.event(Event::Action(action, 1), now);
    let _ = press(&mut reader, Action::Toggle);
    assert_eq!(reader.play_hint(), Some("pause"));
    assert_eq!(reader.follow_hint(), "play larger");
    assert!(matches!(press(&mut reader, Action::Accept), Outcome::Message(u) if u == "sky.gif"));
    let _ = press(&mut reader, Action::Right);
    assert_eq!(reader.play_hint(), Some("play"));
    let _ = press(&mut reader, Action::Toggle);
    assert_eq!(reader.pictures.take_request().unwrap().0, sky);
    assert_eq!(reader.follow_hint(), "follow");
    assert!(matches!(press(&mut reader, Action::Accept), Outcome::Message(u) if u == "more.md"));
    reader.release_layout();
    assert!(reader.pictures.wake_at().is_none());
}

#[test]
fn opening_an_animation_plays_it_once_and_history_shows_the_still() {
    let mut pictures = graphics();
    let target = Target::Linked;
    let animated = || {
        Ok(Picture {
            animated: true,
            ..image()
        })
    };
    pictures.play_on_open = true;
    pictures.show(std::iter::once(&target));
    assert!(pictures.receive(target.clone(), animated()));
    assert_eq!(
        pictures.fit(&target, 160, 60).unwrap(),
        Rect::new(0, 3, 160, 53)
    );
    assert!(pictures.take_request().is_some());
    pictures.show(std::iter::empty());
    pictures.show(std::iter::once(&target));
    assert!(pictures.receive(target.clone(), animated()));
    assert_eq!(pictures.play_hint(&target, None), "play");
    assert!(pictures.take_request().is_none());
    pictures.play_on_open = true;
    assert!(pictures.receive(target.clone(), Ok(image())));
    assert!(pictures.take_request().is_none());
    assert_eq!(
        pictures.fit(&target, 160, 60).unwrap(),
        Rect::new(0, 3, 160, 53)
    );
}

#[test]
fn waiting_for_a_poster_needs_no_timer_and_stale_results_are_discarded() {
    use std::time::Instant;

    let source = Source::Demo("welcome.md".into());
    let mut app = App::ready(Library::demo(), Some(source.clone()), None);
    let target = Target::Inline("sky.png".into());
    let show = |app: &mut App| {
        let page = app.screens.current_state_mut().page_mut().unwrap();
        page.pictures = graphics();
        page.pictures.show(std::iter::once(&target));
    };
    show(&mut app);
    assert!(app.wake_at().unwrap() <= Instant::now());
    let (send, task) = mpsc::channel();
    app.loading = Some(Loading::Poster {
        visit: app.screens.current_id(),
        target: target.clone(),
        task,
    });
    assert!(!app.poll_pictures());
    assert!(app.wake_at().is_none());
    app.navigate(Location::Library);
    app.navigate(Location::Document(source, String::new()));
    show(&mut app);
    assert!(send.send(Ok(image())).is_ok());
    assert!(!app.poll_pictures());
    let page = app.screens.current().state.page().unwrap();
    assert!(page.pictures.pixels(&target).is_none());
    assert!(
        matches!(app.loading, Some(Loading::Poster { visit, .. }) if visit == app.screens.current_id())
    );
}

#[test]
fn hidden_tabs_finish_the_still_but_do_not_start_or_advance_motion() {
    use myr::terminal::ConfiguredApplication;
    use std::time::Instant;

    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().canonicalize().unwrap().join("book.md");
    fs::write(&file, "![Spiral](sky.gif)").unwrap();
    let mut app = App::ready(Library::file(file.clone()), Some(Source::File(file)), None);
    app.on_terminal_focus(false);
    let reader = app.screens.current_state_mut().page_mut().unwrap();
    reader.pictures = graphics();
    reader.reflow(80, 30);
    assert!(app.wake_at().is_some());

    let sky = Target::Inline("sky.gif".into());
    app.finish_picture(
        sky.clone(),
        Ok(Picture {
            animated: true,
            ..image()
        }),
    );
    let reader = app.screens.current_state_mut().page_mut().unwrap();
    let now = Instant::now();
    reader.pictures.toggle(sky, Some(0), now);
    assert!(!app.on_tick(now));
    assert!(app.loading.is_none() && app.wake_at().is_none());
    app.on_terminal_focus(true);
    assert_eq!(app.wake_at(), Some(now));
}

#[test]
fn inline_images_fit_one_page_and_keep_their_outer_link_and_copy_text() {
    let doc = Document::parse("Before [![Sun *rise*](sky.png)](more.md) after", "Chapter");
    let mut reader = Reader::new(Arc::new(doc), Position::default());
    reader.reflow(60, 12);
    assert!(reader.pictures.pending().is_none());
    assert!(
        reader
            .copy_text()
            .unwrap()
            .contains("Before [image: Sun rise] after")
    );

    reader.pictures = graphics();
    reader.reflow(61, 12);
    let sky = Target::Inline("sky.png".into());
    assert_eq!(reader.pictures.pending(), Some(&sky));
    assert!(reader.pictures.receive(sky, Ok(image())));
    reader.reflow(60, 12);
    let page = &reader.layout.as_ref().unwrap().pages[0];
    let figures = page
        .iter()
        .flat_map(|l| l.placements(&reader.document))
        .collect::<Vec<_>>();
    assert_eq!(figures.len(), 1);
    assert_eq!(figures[0].area, Rect::new(17, 0, 26, 10));
    assert_eq!(figures[0].link, Some(0));
    assert_eq!(reader.target(), Some("more.md"));
    assert_eq!(
        reader.copy_text().unwrap().trim(),
        "Before\n[image: Sun rise]\nafter"
    );
}

#[test]
fn printed_screenshots_fit_the_page_instead_of_the_terminal_grid() {
    let mut reader = Reader::new(
        Arc::new(Document::parse("![App](app.png)", "Screenshots")),
        Position::default(),
    );
    reader.pictures = graphics();
    assert!(reader.enable_book(true));
    reader.pictures.page_cell = Some([10., 32.]);
    reader.reflow(57, 22);
    let app = Target::Inline("app.png".into());
    assert!(reader.pictures.receive(app.clone(), Ok(image())));
    assert_eq!(
        reader.pictures.fit(&app, 57, 17),
        Some(Rect::new(0, 2, 57, 13))
    );
    reader.enable_book(false);
    assert_eq!(
        reader.pictures.fit(&app, 57, 17),
        Some(Rect::new(5, 0, 47, 17))
    );
}

#[test]
fn an_authored_leaf_can_give_its_picture_the_space_below_the_title() {
    let doc = Document::parse("# Night\n\n![Sky](sky.png)\n\n---\n\nMorning.", "Sky");
    let sky = Target::Inline("sky.png".into());
    let mut pictures = graphics();
    pictures.page_cell = pictures.cell;
    pictures.show(std::iter::once(&sky));
    assert!(pictures.receive(sky, Ok(image())));
    let layout = Pagination::typeset(&doc, 60, 22, &pictures, &Default::default(), Some(|_| 1.));
    assert_eq!(layout.pages.len(), 2);
    let mut images = layout.pages[0]
        .iter()
        .flat_map(|line| line.placements(&doc));
    assert_eq!(images.next().unwrap().area.height, 20);
    assert!(images.next().is_none());
    assert_eq!(layout.page_start(1).block, 2);
}

#[test]
fn a_short_ending_and_its_link_fit_with_their_illustration() {
    let source = "![Sky](sky.png)\n\nLook.\n\nWhere?\n\n[Here.](here.md)";
    let sky = Target::Inline("sky.png".into());
    let mut pictures = graphics();
    pictures.page_cell = pictures.cell;
    pictures.show(std::iter::once(&sky));
    assert!(pictures.receive(sky, Ok(image())));
    for (section, markdown) in [
        (0, format!("{source}\n\n---\n\nMorning.")),
        (1, format!("Morning.\n\n---\n\n{source}")),
    ] {
        let doc = Document::parse(&markdown, "Sky");
        let layout =
            Pagination::typeset(&doc, 36, 14, &pictures, &Default::default(), Some(|_| 1.));
        assert_eq!(layout.pages.len(), 2);
        let page = &layout.pages[section];
        let area = page[0].placements(&doc).next().unwrap().area;
        assert_eq!(area, Rect::new(4, 0, 27, 10));
        assert_eq!(page.iter().map(|l| l.height()).sum::<f32>(), 14.);
        let links = layout.links(&doc, section);
        assert_eq!(links.iter().map(|l| l.0).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(layout.page_at(links[1].1), section);
        assert!(layout.links(&doc, 1 - section).is_empty());
    }
}

#[test]
fn standalone_image_borders_share_paragraph_spacing_without_changing_copy_text() {
    let doc = Document::parse("Before\n\n![Sky](sky.png)\n\nAfter", "Chapter");
    let mut reader = Reader::new(Arc::new(doc), Position::default());
    reader.pictures = graphics();
    reader.reflow(61, 12);
    assert!(
        reader
            .pictures
            .receive(Target::Inline("sky.png".into()), Ok(image()))
    );
    reader.reflow(60, 12);

    assert_eq!(reader.page_count(), 1);
    assert_eq!(
        reader.copy_text().unwrap().trim(),
        "Before\n\n[image: Sky]\n\nAfter"
    );
}

#[test]
fn focus_frames_one_occurrence_in_the_selected_text_color_without_moving_it() {
    use myr::{
        keys::Action,
        render::{Modifier, Surface},
        theme::{BuiltinTheme, Theme},
        widget::{Event, View},
    };
    let doc = Document::parse(
        "[Start](#top)\n\n| A | B |\n| --- | --- |\n| ![A](sky.png) | ![B](sky.png) |",
        "Guide",
    );
    let mut reader = Reader::new(Arc::new(doc), Position::default());
    reader.pictures = graphics();
    reader.reflow(60, 24);
    assert!(
        reader
            .pictures
            .receive(Target::Inline("sky.png".into()), Ok(image()))
    );
    reader.layout = None;
    let draw = |reader: &mut Reader, theme: Theme, focused| {
        let mut surface = Surface::new(68, 26);
        surface.draw(|frame| {
            theme.background(frame, frame.area());
            reader.render(
                frame,
                View {
                    area: frame.area(),
                    outer: frame.area(),
                    focused,
                    bordered: false,
                    theme,
                },
            );
        });
        surface
    };
    let theme = Theme::builtin(BuiltinTheme::CatppuccinMocha, true);
    let start = draw(&mut reader, theme, true);
    let text = start
        .buffer()
        .content
        .iter()
        .find(|cell| cell.symbol() == "S")
        .unwrap();
    assert!(text.modifier.contains(Modifier::REVERSED));
    let has_edge = |surface: &Surface| surface.text().contains(['▁', '▔', '▕', '▏']);
    assert!(!has_edge(&start));
    let next = |reader: &mut Reader| {
        let _ = reader.event(Event::Action(Action::Right, 1), std::time::Instant::now());
    };
    next(&mut reader);
    let left = draw(&mut reader, theme, true);
    let check_border = |surface: &Surface| {
        let buf = surface.buffer();
        let edge = |symbol: &str| {
            buf.content
                .iter()
                .enumerate()
                .filter(|(_, cell)| cell.symbol() == symbol)
                .map(|(index, cell)| {
                    assert_eq!(cell.fg, text.fg);
                    buf.pos_of(index)
                })
                .collect::<Vec<_>>()
        };
        let top = edge("▁");
        let side = edge("▕");
        let &(x, y) = top.first().expect("upper edge");
        let w = top.len() as u16;
        let h = side.len() as u16;
        assert!(h > 0);
        let row = |y| (x..x + w).map(|col| (col, y)).collect::<Vec<_>>();
        let column = |x| (y + 1..=y + h).map(|row| (x, row)).collect::<Vec<_>>();
        assert_eq!(top, row(y));
        assert_eq!(edge("▔"), row(y + h + 1));
        assert_eq!(side, column(x - 1));
        assert_eq!(edge("▏"), column(x + w));
        x
    };
    let left_x = check_border(&left);
    let check_table = |surface: &Surface| {
        for (i, cell) in start.buffer().content.iter().enumerate() {
            if cell.symbol() == "│" {
                assert_eq!(surface.buffer().content[i], *cell);
            }
        }
    };
    check_table(&left);
    next(&mut reader);
    let right = draw(&mut reader, theme, true);
    assert!(check_border(&right) > left_x);
    check_table(&right);
    assert!(!has_edge(&draw(&mut reader, theme, false)));
}

#[test]
fn collapsed_sections_do_not_request_or_keep_image_pixels() {
    use myr::{keys::Action, widget::Event};

    let doc = Document::parse(
        "<details>\n<summary>Photos</summary>\n\n![Sky](sky.png)\n\n</details>",
        "guide",
    );
    let mut reader = Reader::new(Arc::new(doc), Position::default());
    reader.pictures = graphics();
    reader.reflow(60, 24);
    let sky = Target::Inline("sky.png".into());
    assert!(reader.pictures.pending().is_none());
    let toggle = Event::Action(Action::Toggle, 1);
    let _ = reader.event(toggle, std::time::Instant::now());
    assert_eq!(reader.pictures.pending(), Some(&sky));
    assert!(reader.pictures.receive(sky.clone(), Ok(image())));
    reader.reflow(61, 24);
    assert!(reader.pictures.pixels(&sky).is_some());
    let _ = reader.event(Event::Action(Action::Toggle, 1), std::time::Instant::now());
    assert!(reader.pictures.pixels(&sky).is_none());
    assert!(reader.pictures.pending().is_none());
    assert!(!reader.copy_text().unwrap().contains("Sky"));
}

#[test]
fn table_images_stay_inside_their_cells_and_reflow_into_a_stack() {
    let doc = Document::parse(
        "| Tiles | Island |\n| --- | --- |\n| ![A](a) | ![Long description](b) |",
        "Comparison",
    );
    let mut pics = graphics();
    let targets = [Target::Inline("a".into()), Target::Inline("b".into())];
    pics.show(targets.iter());
    for t in targets {
        assert!(pics.receive(t, Ok(image())));
    }
    for (width, height) in [(61, 22), (18, 12), (8, 6)] {
        let layout = Pagination::layout(&doc, width, height, &pics, &Default::default());
        let mut regions = vec![];
        for (i, lines) in layout.pages.iter().enumerate() {
            let mut y = 0;
            for line in lines {
                for p in line.placements(&doc) {
                    assert_eq!(p.link, Some(regions.len()));
                    let mut region = p.area;
                    region.y += y;
                    assert!(region.bottom() <= height && region.right() <= width);
                    regions.push((i, region));
                }
                y += line.rows;
            }
            assert!(y <= height);
        }
        assert_eq!(regions.len(), 2);
        let (a, b) = (regions[0], regions[1]);
        assert!(a.0 != b.0 || !a.1.intersects(b.1));
        if width == 61 {
            assert_eq!((a.0, a.1.y), (b.0, b.1.y));
            assert_eq!(b.1.x - a.1.right(), 3);
        }
    }
}

#[test]
fn only_visible_images_load_and_late_results_cannot_replace_another_page() {
    let doc = Document::parse("![First](one)\n\n![Next](two)", "Book");
    let mut reader = Reader::new(Arc::new(doc), Position::default());
    reader.pictures = graphics();
    reader.reflow(40, 2);
    let first = reader.pictures.pending().unwrap().clone();
    assert_eq!(first, Target::Inline("one".into()));
    reader.turn(true, 1);
    assert!(!reader.pictures.receive(first, Ok(image())));
    let second = reader.pictures.pending().unwrap().clone();
    assert_eq!(second, Target::Inline("two".into()));
    reader.pictures.receive(second.clone(), Ok(image()));
    reader.release_layout();
    assert!(reader.pictures.pixels(&second).is_none());
    assert_eq!(reader.pictures.size(&second), Some([600, 400]));
}

#[test]
fn a_failed_image_waits_for_a_graphics_toggle_before_retrying() {
    let target = Target::Inline("later.png".into());
    let mut pictures = graphics();
    pictures.show(std::iter::once(&target));
    assert!(pictures.receive(target.clone(), Err("Missing picture".into())));
    pictures.show(std::iter::once(&target));
    assert!(pictures.pending().is_none());

    pictures.configure(false);
    pictures.show(std::iter::once(&target));
    assert!(pictures.pending().is_none());
    pictures.configure(true);
    pictures.show(std::iter::once(&target));
    assert_eq!(pictures.pending(), Some(&target));
}

#[test]
fn linked_photos_use_the_signature_before_the_text_limit_and_keep_the_path() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let file = root.join("photo.bin");
    fs::write(&file, b"\x89PNG\r\n\x1a\n").unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&file)
        .unwrap()
        .set_len(1_048_577)
        .unwrap();
    let book = Library::file(root.join("chapter.md"));
    let (source, _) = book.resolve(&book.entries[0].source, "photo.bin").unwrap();
    let mut reader = Reader::new(book.load(&source).unwrap(), Position::default());
    reader.pictures = graphics();
    reader.reflow(90, 25);
    assert_eq!(reader.pictures.pending(), Some(&Target::Linked));
    assert_eq!(reader.copy_text().as_deref(), file.to_str());
    reader
        .pictures
        .receive(Target::Linked, Err("Cannot decode".into()));
    assert!(reader.pictures.pending().is_none());
    assert_eq!(reader.pictures.label(), Some("Cannot decode"));
}
