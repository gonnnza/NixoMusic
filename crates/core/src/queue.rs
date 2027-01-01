use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueEntry {
    pub path: PathBuf,
    pub title: String,
    pub artists: Vec<String>,
    pub duration_secs: u32,
    /// Si es true, la ruta es una URL de streaming (YouTube Music / InnerTube)
    /// Si es false, la ruta es un archivo local
    pub is_streaming: bool,
}

/// Una entrada se identifica por su posición en esta sesión, no por la ruta.
#[derive(Default)]
pub struct PlaybackQueue {
    entries: Vec<QueueEntry>,
    current: Option<usize>,
}

impl PlaybackQueue {
    pub fn replace(&mut self, entries: Vec<QueueEntry>) {
        self.entries = entries;
        self.current = None;
    }

    pub fn entries(&self) -> &[QueueEntry] {
        &self.entries
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    pub fn entry(&self, index: usize) -> Option<&QueueEntry> {
        self.entries.get(index)
    }

    pub fn push(&mut self, entry: QueueEntry) -> usize {
        let index = self.entries.len();
        self.entries.push(entry);
        index
    }

    pub fn select(&mut self, index: usize) -> bool {
        if index >= self.entries.len() {
            return false;
        }
        self.current = Some(index);
        true
    }

    pub fn next_index(&self) -> Option<usize> {
        let next = self.current.map_or(0, |index| index + 1);
        (next < self.entries.len()).then_some(next)
    }

    pub fn remove(&mut self, index: usize) -> bool {
        if self.current == Some(index) || index >= self.entries.len() {
            return false;
        }
        self.entries.remove(index);
        if let Some(current) = &mut self.current
            && index < *current
        {
            *current -= 1;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str) -> QueueEntry {
        QueueEntry {
            path: format!("{title}.wav").into(),
            title: title.into(),
            artists: vec![],
            duration_secs: 2,
            is_streaming: false,
        }
    }

    #[test]
    fn removing_pending_entry_preserves_order_and_allows_duplicates() {
        let mut queue = PlaybackQueue::default();
        for title in ["first", "remove", "third", "first"] {
            queue.push(entry(title));
        }
        assert!(queue.select(0));
        assert!(!queue.remove(0));
        assert!(queue.remove(1));
        assert_eq!(
            queue.entry(queue.next_index().unwrap()).unwrap(),
            &entry("third")
        );
        assert!(queue.select(2));
        assert!(queue.remove(0));
        assert_eq!(queue.current(), Some(1));
        assert_eq!(queue.entry(1).unwrap(), &entry("first"));
        assert!(queue.next_index().is_none());
    }
}
