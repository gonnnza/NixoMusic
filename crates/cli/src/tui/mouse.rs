use crossterm::event::KeyCode;
use ratatui::layout::Rect;


#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ListId {
    Tracks,
    Groups,
    Search,
    Queue,
    Downloads,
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
