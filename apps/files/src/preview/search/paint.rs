use super::Search;
use myr::{
    input_area::{InputLine, InputPresentation},
    render::{Frame, Line, Modifier, Paragraph, Span, Wrap},
    scroll::{ScrollMetrics, ScrollState},
    text::SemanticLine,
    theme::{Role, Theme},
    widget::View,
};
use std::ops::Range;

fn rows(text: &str, width: u16) -> usize {
    Paragraph::new(text)
        .wrap(Wrap { trim: false })
        .line_count(width)
        .max(1)
}

fn wrapped_row(text: &str, byte: usize, width: u16) -> usize {
    // Wrapping can move a whole word even when its first character still fits.
    let before = text[..byte].rsplit(char::is_whitespace).next().unwrap();
    let after = text[byte..].split(char::is_whitespace).next().unwrap();
    let word = &text[byte - before.len()..byte + after.len()];
    let end = if !after.is_empty() && Span::raw(word).width() <= usize::from(width) {
        byte + after.len()
    } else {
        byte + text[byte..].chars().next().unwrap().len_utf8()
    };
    rows(&text[..end], width) - 1
}

pub(super) fn first_visible(source: &str, scroll: &ScrollState, wrap: bool) -> usize {
    let width = scroll.text_area().map_or(0, |area| area.width);
    let mut offset = scroll.offset();
    let mut start = 0;
    for line in source.split('\n') {
        if offset == 0 {
            break;
        }
        let height = if wrap { rows(line, width) } else { 1 };
        if height > offset {
            let bytes: Vec<_> = line.char_indices().map(|(i, _)| i).collect();
            let first = bytes.partition_point(|&byte| wrapped_row(line, byte, width) < offset);
            start += bytes.get(first).copied().unwrap_or(line.len());
            break;
        }
        offset -= height;
        start += line.len() + 1;
    }
    start
}

impl Search {
    pub fn render(
        &mut self,
        frame: &mut Frame,
        mut view: View,
        source: &str,
        lines: &[SemanticLine],
        scroll: &mut ScrollState,
        wrap: bool,
    ) {
        if self.editing() {
            let prompt = InputLine {
                title: "Find",
                prefix: self.query.prefix(),
                presentation: InputPresentation::Reserved,
                active: view.focused,
            };
            if view.bordered {
                prompt.render_on_border(frame, view.outer, &self.query.input, view.theme);
            } else {
                prompt.render(frame, view.area, &self.query.input, view.theme);
                view.area = prompt.presentation.content(view.area);
            }
        }
        let current = self.query.hits.get(self.query.current);
        let mut width = view.area.width;
        if let Some(hit) = current
            && (self.center || !wrap)
        {
            let metrics = ScrollMetrics {
                visible: usize::from(view.area.height),
                total: if wrap {
                    rows(source, width) + lines.len().saturating_sub(source.lines().count())
                } else {
                    lines.len()
                },
                offset: 0,
            };
            width = metrics.content_area(view.area).width;
            if self.center && width > 0 && metrics.visible > 0 {
                let row = if wrap {
                    wrapped_row(source, hit.start, width)
                } else {
                    source[..hit.start].matches('\n').count()
                };
                scroll.restore_offset(row.saturating_sub(metrics.visible / 2));
                self.center = false;
            }
        }
        let mut index = 0;
        let mut start = 0;
        let marked = lines
            .iter()
            .map(|line| {
                let mut line = line.resolve(view.theme);
                let end = start + line.spans.iter().map(|s| s.content.len()).sum::<usize>();
                let first = index;
                while self
                    .query
                    .hits
                    .get(index)
                    .is_some_and(|hit| hit.start < end)
                {
                    index += 1;
                }
                if first < index {
                    let mut skip = start;
                    if !wrap
                        && let Some(hit) = current
                        && (start..end).contains(&hit.start)
                        && Span::raw(&source[start..hit.end]).width() > usize::from(width)
                    {
                        skip = hit.start;
                    }
                    line = highlight(
                        line,
                        start,
                        skip,
                        &self.query.hits[first..index],
                        current,
                        view.theme,
                    );
                }
                start = end + 1;
                line
            })
            .collect::<Vec<_>>();
        scroll.render_text_with_wrap(frame, view.area, marked, view.theme, wrap);
    }
}

// Match offsets refer to the full preview. A single match can cross several syntax spans.
fn highlight(
    mut line: Line<'static>,
    mut start: usize,
    skip: usize,
    hits: &[Range<usize>],
    current: Option<&Range<usize>>,
    theme: Theme,
) -> Line<'static> {
    let active = theme
        .style(Role::Warning)
        .add_modifier(Modifier::BOLD | Modifier::REVERSED)
        .remove_modifier(Modifier::DIM);
    let other = theme
        .style(Role::Accent)
        .add_modifier(Modifier::UNDERLINED)
        .remove_modifier(Modifier::DIM);
    let mut hits = hits.iter().peekable();
    for span in std::mem::take(&mut line.spans) {
        let end = start + span.content.len();
        let mut pos = start.max(skip);
        while pos < end {
            while hits.peek().is_some_and(|hit| hit.end <= pos) {
                hits.next();
            }
            let (until, style) = match hits.peek() {
                Some(hit) if hit.start <= pos => {
                    let overlay = if Some(*hit) == current { active } else { other };
                    (end.min(hit.end), span.style.patch(overlay))
                }
                Some(hit) => (end.min(hit.start), span.style),
                None => (end, span.style),
            };
            line.push_span(Span::styled(
                span.content[pos - start..until - start].to_owned(),
                style,
            ));
            pos = until;
        }
        start = end;
    }
    line
}
