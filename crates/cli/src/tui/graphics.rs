use std::{
    env,
    io::{self, Write},
    sync::Arc,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use crossterm::{
    cursor::{MoveTo, RestorePosition, SavePosition},
    queue,
};
use ratatui::layout::Rect;

pub(super) struct InlineCover {
    pub area: Rect,
    pub png: Arc<[u8]>,
}

pub(super) struct Graphics {
    id: u32,
    current: Option<InlineCover>,
}

impl Graphics {
    pub fn detect() -> Option<Self> {
        if env::var_os("TMUX").is_some()
            || env::var_os("STY").is_some()
            || env::var("NIXOMUSIC_COVER_GRAPHICS").ok().as_deref() == Some("0")
        {
            return None;
        }
        let term = env::var("TERM").unwrap_or_default();
        let program = env::var("TERM_PROGRAM").unwrap_or_default();
        if !(matches!(term.as_str(), "xterm-kitty" | "xterm-ghostty") || program == "ghostty") {
            return None;
        }
        Some(Self {
            id: std::process::id().max(1),
            current: None,
        })
    }

    pub fn sync(&mut self, next: Option<&InlineCover>) -> io::Result<()> {
        if self
            .current
            .as_ref()
            .zip(next)
            .is_some_and(|(current, next)| {
                current.area == next.area && Arc::ptr_eq(&current.png, &next.png)
            })
        {
            return Ok(());
        }
        self.clear()?;
        if let Some(next) = next {
            let mut out = io::stdout().lock();
            queue!(out, SavePosition, MoveTo(next.area.x, next.area.y))?;
            send_png(&mut out, self.id, next)?;
            queue!(out, RestorePosition)?;
            out.flush()?;
            self.current = Some(InlineCover {
                area: next.area,
                png: Arc::clone(&next.png),
            });
        }
        Ok(())
    }

    pub fn clear(&mut self) -> io::Result<()> {
        if self.current.is_some() {
            let mut out = io::stdout().lock();
            write!(out, "\x1b_Ga=d,d=I,i={},q=2\x1b\\", self.id)?;
            out.flush()?;
            self.current = None;
        }
        Ok(())
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        let _ = self.clear();
    }
}

fn send_png(out: &mut impl Write, id: u32, cover: &InlineCover) -> io::Result<()> {
    let encoded = STANDARD.encode(&cover.png);
    let mut chunks = encoded.as_bytes().chunks(4096).peekable();
    if let Some(chunk) = chunks.next() {
        write!(
            out,
            "\x1b_Ga=T,t=d,f=100,i={id},q=2,C=1,c={},r={},m={};",
            cover.area.width,
            cover.area.height,
            u8::from(chunks.peek().is_some()),
        )?;
        out.write_all(chunk)?;
        out.write_all(b"\x1b\\")?;
    }
    while let Some(chunk) = chunks.next() {
        write!(out, "\x1b_Gm={},q=2;", u8::from(chunks.peek().is_some()))?;
        out.write_all(chunk)?;
        out.write_all(b"\x1b\\")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_frames_use_bounded_chunks_and_the_dimensions_of_the_inline_panel() {
        let cover = InlineCover {
            area: Rect::new(20, 4, 48, 24),
            png: Arc::from(vec![42; 5000]),
        };
        let mut output = Vec::new();
        send_png(&mut output, 71, &cover).unwrap();
        let stream = String::from_utf8(output).unwrap();
        let parts: Vec<_> = stream.split("\x1b\\").collect();
        assert!(parts[0].starts_with("\x1b_Ga=T,t=d,f=100,i=71,q=2,C=1,c=48,r=24,m=1;"));
        assert!(parts[1].starts_with("\x1b_Gm=0,q=2;"));
        assert_eq!(parts[2], "");
        assert_eq!(parts[0].split_once(';').unwrap().1.len(), 4096);
        let data = format!(
            "{}{}",
            parts[0].split_once(';').unwrap().1,
            parts[1].split_once(';').unwrap().1
        );
        assert_eq!(STANDARD.decode(data).unwrap(), cover.png.as_ref());
    }
}
