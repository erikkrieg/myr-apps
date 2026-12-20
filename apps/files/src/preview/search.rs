use myr::{
    event::KeyCode,
    focus::{Mode, PaneId},
    input::TextInput,
    keys::{Action, Binding, BindingGroup, CommandScope, Key},
    render::Line,
    scroll::ScrollState,
    theme::{Role, Theme},
    widget::Event,
};
use regex::RegexBuilder;
use std::{mem, ops::Range};

mod paint;

pub const FORWARD: Action = Action::Custom("findForward");
pub const BACKWARD: Action = Action::Custom("findBackward");
pub const NEXT: Action = Action::Custom("nextMatch");
pub const PREVIOUS: Action = Action::Custom("previousMatch");

pub fn bindings(pane: PaneId) -> impl Iterator<Item = Binding> {
    [
        Binding::new(vec![Key::char('/')], FORWARD, "Search forward"),
        Binding::new(vec![Key::char('?')], BACKWARD, "Search backward"),
        Binding::new(vec![Key::char('n')], NEXT, "Next match in search direction"),
        Binding::new(
            vec![Key::char('N')],
            PREVIOUS,
            "Previous match in search direction",
        ),
        Binding::new(vec![Key::code(KeyCode::F(1))], Action::Help, "Show help"),
        Binding::new(
            vec![Key::code(KeyCode::Enter)],
            Action::Accept,
            "Keep search",
        )
        .modes(&[Mode::Filter]),
        Binding::new(
            vec![Key::code(KeyCode::Esc)],
            Action::Escape,
            "Cancel search",
        )
        .modes(&[Mode::Filter]),
    ]
    .into_iter()
    .map(move |b| {
        b.pane(pane)
            .group(BindingGroup::Search)
            .command_scope(CommandScope::Pane)
    })
}

#[derive(Default)]
struct Query {
    input: TextInput,
    backward: bool,
    hits: Vec<Range<usize>>,
    current: usize,
}

impl Query {
    fn prefix(&self) -> &'static str {
        if self.backward { "?" } else { "/" }
    }

    fn find(&mut self, source: &str, anchor: usize) {
        self.hits.clear();
        let text = self.input.value();
        if text.is_empty() || text.len() > super::PREVIEW_BYTES {
            return;
        }
        let Ok(needle) = RegexBuilder::new(&regex::escape(text))
            .case_insensitive(!text.chars().any(char::is_uppercase))
            .build()
        else {
            return;
        };
        self.hits
            .extend(needle.find_iter(source).map(|m| m.range()));
        if !self.hits.is_empty() {
            let next = self.hits.partition_point(|hit| hit.start < anchor);
            self.current = if self.backward {
                next.checked_sub(1).unwrap_or(self.hits.len() - 1)
            } else {
                next % self.hits.len()
            };
        }
    }

    fn jump(&mut self, reverse: bool, count: usize) {
        let len = self.hits.len();
        if len > 0 {
            let step = count % len;
            let delta = if self.backward ^ reverse {
                len - step
            } else {
                step
            };
            self.current = (self.current + delta) % len;
        }
    }
}

struct Origin {
    prior: Query,
    offset: usize,
    anchor: usize,
}

#[derive(Default)]
pub struct Search {
    query: Query,
    origin: Option<Origin>,
    center: bool,
}

impl Search {
    pub fn editing(&self) -> bool {
        self.origin.is_some()
    }

    pub fn active(&self) -> bool {
        self.editing() || !self.query.input.value().is_empty()
    }

    pub fn status(&self, theme: Theme, width: u16) -> Option<Line<'static>> {
        let q = &self.query;
        if q.input.value().is_empty() {
            return None;
        }
        let (count, role) = if q.hits.is_empty() {
            ("No matches".to_string(), Role::Warning)
        } else {
            (
                format!("[{}/{}]", q.current + 1, q.hits.len()),
                Role::Accent,
            )
        };
        // Myr clips the right title to half the border. Reserve the count first.
        let room = usize::from(width / 2).saturating_sub(count.len() + 5);
        let mut line = Line::default();
        if !self.editing() && room > 0 {
            line.push_span(theme.span(q.prefix(), Role::Accent));
            let query = Line::raw(q.input.value());
            line.push_span(myr::table::clip(&query, room).to_string());
            line.push_span(" ");
        }
        line.push_span(theme.span(count, role));
        Some(line)
    }

    pub fn handle(
        &mut self,
        event: &Event,
        source: &str,
        scroll: &mut ScrollState,
        wrap: bool,
    ) -> bool {
        match event {
            Event::Action(action @ (FORWARD | BACKWARD), _) => {
                let anchor = self.query.hits.get(self.query.current).map_or_else(
                    || paint::first_visible(source, scroll, wrap),
                    |hit| hit.start + usize::from(*action == FORWARD),
                );
                self.origin = Some(Origin {
                    prior: mem::take(&mut self.query),
                    offset: scroll.offset(),
                    anchor,
                });
                self.query.backward = *action == BACKWARD;
                self.center = false;
            }
            Event::Action(Action::Escape, _) if self.active() => {
                self.query = if let Some(origin) = self.origin.take() {
                    scroll.restore_offset(origin.offset);
                    origin.prior
                } else {
                    Query::default()
                };
                self.center = false;
            }
            Event::Action(Action::Accept, _) if self.editing() => {
                let origin = self.origin.take().unwrap();
                if self.query.input.value().is_empty() {
                    self.query.input = origin.prior.input;
                    self.query.find(source, origin.anchor);
                }
                self.center = !self.query.hits.is_empty();
            }
            Event::Action(action @ (NEXT | PREVIOUS), count) => {
                self.query.jump(*action == PREVIOUS, *count);
                self.center = !self.query.hits.is_empty();
            }
            _ if self.editing() => {
                let origin = self.origin.as_ref().unwrap();
                match event {
                    Event::Key(key) => {
                        if !self.query.input.edit(*key) {
                            return true;
                        }
                    }
                    Event::Paste(text) => self.query.input.insert(text),
                    _ => return false,
                }
                self.query.find(source, origin.anchor);
                self.center = !self.query.hits.is_empty();
                if !self.center {
                    scroll.restore_offset(origin.offset);
                }
            }
            _ => return false,
        }
        true
    }
}
