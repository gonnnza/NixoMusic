use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use super::state::{Overlay, State};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ListId {
    Tracks,
    Groups,
    Search,
    Queue,
    Downloads,
    Themes,
}

impl ListId {
    fn activate(self) -> KeyCode {
        match self {
            Self::Tracks => KeyCode::Char('p'),
            Self::Groups => KeyCode::Right,
            _ => KeyCode::Enter,
        }
    }

    fn index(self, state: &State) -> usize {
        match self {
            Self::Tracks => state.selected.unwrap_or_default(),
            Self::Groups => state.group,
            Self::Search => state.online_list().map_or(0, |search| search.index()),
            Self::Queue => state.queue_selection,
            Self::Downloads => state.download_selection,
            Self::Themes => match state.overlay {
                Some(Overlay::Themes(index)) => index,
                _ => 0,
            },
        }
    }

    fn len(self, state: &State) -> usize {
        match self {
            Self::Tracks => state.visible.len(),
            Self::Groups => state.groups.len() + 1,
            Self::Search => state
                .online_list()
                .map_or(0, |search| search.result_count()),
            Self::Queue => state.playback.queue.len(),
            Self::Downloads => state.downloads.len(),
            Self::Themes => super::theme::Theme::ALL.len(),
        }
    }

    fn select(self, state: &mut State, index: usize) -> bool {
        if index >= self.len(state) {
            return false;
        }
        match self {
            Self::Tracks => {
                state.group_focused = false;
                state.selected = Some(index);
            }
            Self::Groups => {
                state.group_focused = true;
                if state.group != index {
                    state.group = index;
                    state.refilter();
                }
            }
            Self::Search => {
                if let Some(search) = state.online_list_mut() {
                    search.select(index);
                }
            }
            Self::Queue => state.queue_selection = index,
            Self::Downloads => state.download_selection = index,
            Self::Themes => state.overlay = Some(Overlay::Themes(index)),
        }
        true
    }
}

struct ListRegion {
    area: Rect,
    id: ListId,
    offset: usize,
    len: usize,
}

#[derive(Default)]
pub(super) struct HitMap {
    body: Rect,
    buttons: Vec<(Rect, KeyCode)>,
    lists: Vec<ListRegion>,
}

impl HitMap {
    pub fn new(body: Rect) -> Self {
        Self {
            body,
            ..Self::default()
        }
    }

    pub fn button(&mut self, area: Rect, key: KeyCode) {
        self.buttons.push((area, key));
    }

    pub fn list(&mut self, area: Rect, id: ListId, offset: usize, len: usize) {
        self.lists.push(ListRegion {
            area,
            id,
            offset,
            len,
        });
    }
}

fn contains(area: Rect, event: &MouseEvent) -> bool {
    event.column >= area.x
        && event.column < area.right()
        && event.row >= area.y
        && event.row < area.bottom()
}

#[derive(Default)]
pub(super) struct Mouse {
    pub hits: HitMap,
    last_click: Option<(ListId, usize, Instant)>,
}

pub(super) enum Response {
    Key(KeyCode),
    Scroll(isize),
    Selected,
    Ignored,
}

impl Mouse {
    pub fn clear_click(&mut self) {
        self.last_click = None;
    }

    pub fn handle(&mut self, state: &mut State, event: MouseEvent) -> Response {
        let region = self
            .hits
            .lists
            .iter()
            .find(|region| contains(region.area, &event));
        let modal = state.overlay.is_none()
            && (state.download_draft.is_some()
                || state.download_confirmation.is_some()
                || state.delete_confirmation.is_some()
                || state.draft.is_some());
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(key) = self
                    .hits
                    .buttons
                    .iter()
                    .find(|(area, _)| contains(*area, &event))
                    .map(|(_, key)| *key)
                {
                    self.clear_click();
                    return Response::Key(key);
                }
                if !modal && let Some(region) = region {
                    let index = region.offset + usize::from(event.row - region.area.y);
                    if index < region.len && region.id.select(state, index) {
                        let click = (region.id, index, Instant::now());
                        let previous = self.last_click.replace(click);
                        if previous.is_some_and(|(list, row, at)| {
                            list == click.0
                                && row == index
                                && at.elapsed() < Duration::from_millis(420)
                        }) {
                            self.clear_click();
                            return Response::Key(click.0.activate());
                        }
                        return Response::Selected;
                    }
                }
                self.clear_click();
                Response::Ignored
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown if !modal => {
                self.last_click = None;
                let delta = if event.kind == MouseEventKind::ScrollUp {
                    -3
                } else {
                    3
                };
                if let Some(region) = region {
                    let id = region.id;
                    let index = id
                        .index(state)
                        .saturating_add_signed(delta)
                        .min(id.len(state).saturating_sub(1));
                    if id.select(state, index) {
                        Response::Selected
                    } else {
                        Response::Ignored
                    }
                } else if contains(self.hits.body, &event) {
                    Response::Scroll(delta)
                } else {
                    Response::Ignored
                }
            }
            _ => Response::Ignored,
        }
    }
}
