use nixomusic_app::playback::{Snapshot, Status};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, List, ListItem, ListState, Paragraph, Wrap},
};

use super::state::{Browse, DownloadDraft, State, detail_fields};

pub(super) fn draw(frame: &mut Frame<'_>, state: &State, progress: Option<(usize, usize)>) {
    let [header, body, status, help] = Layout::vertical([
        Constraint::Length(if frame.area().height >= 8 { 2 } else { 1 }),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    draw_header(frame, header, state);
    if state.settings_open {
        let lines = state
            .settings
            .iter()
            .map(|(key, value)| {
                Line::from(vec![
                    Span::styled(format!("{key}: "), Style::default().fg(Color::Cyan)),
                    Span::raw(safe_text(value)),
                ])
            })
            .collect::<Vec<_>>();
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(panel(" Ajustes efectivos ".into(), true)),
            body,
        );
    } else if state.downloads_open {
        draw_downloads(frame, body, state);
    } else if state.queue_open {
        draw_queue(frame, body, state);
    } else if let Some(detail) = &state.details {
        let text = match detail_fields(detail) {
            Ok(fields) => fields
                .iter()
                .map(|(key, value)| format!("{key}: {value}"))
                .collect::<Vec<_>>()
                .join("\n"),
            Err(error) => error.to_string(),
        };
        frame.render_widget(
            Paragraph::new(text)
                .block(Block::bordered().title(" NixoMusic · Detalles "))
                .wrap(Wrap { trim: false })
                .scroll((state.details_offset, 0)),
            body,
        );
    } else {
        draw_browser(frame, body, state);
    }
    if let Some(draft) = &state.download_draft {
        let prompt = match draft {
            DownloadDraft::Url(url) => format!("URL autorizada: {}", safe_text(url)),
            DownloadDraft::Name { name, .. } => {
                format!("Nombre (ej. pista.flac): {}", safe_text(name))
            }
        };
        frame.render_widget(Paragraph::new(prompt), status);
    } else if let Some(filter) = &state.draft {
        frame.render_widget(Paragraph::new(format!("/{}", safe_text(filter))), status);
    } else if let Some((done, total)) = progress {
        let fraction = if total == 0 {
            0.0
        } else {
            (done.min(total) as f64) / total as f64
        };
        let label = if total == 0 {
            "Buscando archivos…".into()
        } else {
            format!("Escaneando: {done}/{total}")
        };
        frame.render_widget(Gauge::default().ratio(fraction).label(label), status);
    } else {
        frame.render_widget(Paragraph::new(safe_text(&state.message)), status);
    }
    let hint = if state.download_draft.is_some() {
        "Enter aceptar · Esc cancelar"
    } else if state.settings_open {
        "Solo lectura · editá config.toml para cambiar ajustes · Esc volver"
    } else if state.draft.is_some() {
        "Enter aplicar · Esc cancelar"
    } else if state.details.is_some() {
        "↑/↓ mover · a añadir · p reproducir · Esc volver · q salir"
    } else if state.downloads_open {
        "a añadir · j/k mover · r iniciar/reanudar · x pausar · Enter reproducir"
    } else if state.queue_open {
        "j/k mover · Enter reproducir · d quitar · Espacio pausa · n/N salto · +/- volumen"
    } else {
        "h/l panel · j/k mover · / filtrar · a añadir · p reproducir · r escanear · q salir"
    };
    frame.render_widget(
        Paragraph::new(hint).style(Style::default().fg(Color::Gray)),
        help,
    );
}

fn draw_header(frame: &mut Frame<'_>, area: Rect, state: &State) {
    let tabs = [
        (Browse::Tracks, "1 Pistas"),
        (Browse::Artists, "2 Artistas"),
        (Browse::Albums, "3 Álbumes"),
    ];
    let mut spans = vec![Span::styled(
        " NixoMusic  ",
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )];
    for (mode, label) in tabs {
        let style = if mode == state.browse
            && !state.queue_open
            && !state.downloads_open
            && !state.settings_open
        {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        };
        spans.push(Span::styled(format!(" {label} "), style));
        spans.push(Span::raw(" "));
    }
    let queue_style = if state.queue_open {
        Style::default()
            .fg(Color::Black)
            .bg(Color::Cyan)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::Gray)
    };
    spans.push(Span::styled(
        format!(" 4 Cola ({}) ", state.playback.queue.len()),
        queue_style,
    ));
    spans.push(Span::raw(" "));
    spans.push(Span::styled(
        " 5 Descargas ",
        if state.downloads_open {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        },
    ));
    spans.push(Span::raw(" "));
    spans.push(Span::styled(
        " 6 Ajustes ",
        if state.settings_open {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        },
    ));
    frame.render_widget(
        Paragraph::new(vec![Line::from(spans), playback_line(&state.playback)]),
        area,
    );
}

fn draw_downloads(frame: &mut Frame<'_>, area: Rect, state: &State) {
    let block = panel(" Descargas offline ".into(), true);
    if state.downloads.is_empty() {
        frame.render_widget(
            Paragraph::new("Sin descargas. Usá `nixomusic download add URL --name cancion.flac`.")
                .wrap(Wrap { trim: true })
                .block(block),
            area,
        );
        return;
    }
    let capacity = usize::from(area.height.saturating_sub(2)).max(1);
    let current = state.download_selection;
    let start = current / capacity * capacity;
    let rows = state
        .downloads
        .iter()
        .skip(start)
        .take(capacity)
        .map(|item| {
            let status = match item.state.as_str() {
                "queued" => "En cola",
                "running" if item.pause_requested => "Pausando",
                "running" => "En curso",
                "paused" => "Pausada",
                "complete" => "Completa",
                "failed" => "Falló",
                _ => "Desconocido",
            };
            let bytes = item.total.map_or_else(
                || format!("{} B", item.bytes),
                |total| format!("{}/{} B", item.bytes, total),
            );
            let error = item
                .error
                .as_deref()
                .map_or_else(String::new, |error| format!(" · {}", safe_text(error)));
            ListItem::new(format!(
                "#{} · {} · {status} · {bytes}{error}",
                item.id,
                safe_text(&item.name)
            ))
        })
        .collect::<Vec<_>>();
    frame.render_stateful_widget(
        List::new(rows)
            .block(block)
            .highlight_symbol("› ")
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED)),
        area,
        &mut ListState::default().with_selected(Some(current - start)),
    );
}

fn playback_line(snapshot: &Snapshot) -> Line<'static> {
    let status = match snapshot.status {
        Status::Buffering => "Cargando audio…",
        Status::Playing => "Reproduciendo",
        Status::Paused => "En pausa",
        Status::Stopped => "Detenido",
        Status::Failed => "Error de audio",
    };
    let track = snapshot.current.and_then(|index| snapshot.queue.get(index));
    let track_summary = track.map_or_else(String::new, |entry| {
        format!(
            " · {} · {} / {}",
            safe_text(&entry.title),
            clock(snapshot.position),
            clock(u64::from(entry.duration_secs))
        )
    });
    Line::from(vec![
        Span::styled(format!(" {status}"), Style::default().fg(Color::Cyan)),
        Span::raw(format!("{track_summary} · Vol {}%", snapshot.volume)),
    ])
}

fn clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn draw_queue(frame: &mut Frame<'_>, area: Rect, state: &State) {
    let block = panel(" Cola de esta sesión ".into(), true);
    if state.playback.queue.is_empty() {
        frame.render_widget(
            Paragraph::new(
                "Cola vacía. En la biblioteca, presioná a para añadir o p para reproducir.",
            )
            .wrap(Wrap { trim: true })
            .block(block),
            area,
        );
        return;
    }
    let capacity = usize::from(area.height.saturating_sub(2)).max(1);
    let selected = state.queue_selection;
    let start = (selected / capacity) * capacity;
    let rows = state
        .playback
        .queue
        .iter()
        .enumerate()
        .skip(start)
        .take(capacity)
        .map(|(index, entry)| {
            let active = if state.playback.current == Some(index) {
                "▶"
            } else {
                " "
            };
            ListItem::new(format!(
                "{active} {}. {} · {}",
                index + 1,
                safe_text(&entry.title),
                clock(u64::from(entry.duration_secs))
            ))
        })
        .collect::<Vec<_>>();
    frame.render_stateful_widget(
        List::new(rows)
            .block(block)
            .highlight_symbol("› ")
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED)),
        area,
        &mut ListState::default().with_selected(Some(selected - start)),
    );
}

fn draw_browser(frame: &mut Frame<'_>, area: Rect, state: &State) {
    if area.width >= 90 {
        let [groups, tracks, preview] = Layout::horizontal([
            Constraint::Percentage(24),
            Constraint::Percentage(46),
            Constraint::Percentage(30),
        ])
        .areas(area);
        draw_groups(frame, groups, state);
        draw_tracks(frame, tracks, state);
        draw_preview(frame, preview, state);
    } else if area.width >= 60 {
        let [groups, tracks] =
            Layout::horizontal([Constraint::Percentage(32), Constraint::Percentage(68)])
                .areas(area);
        draw_groups(frame, groups, state);
        draw_tracks(frame, tracks, state);
    } else if state.group_focused {
        draw_groups(frame, area, state);
    } else {
        draw_tracks(frame, area, state);
    }
}

fn panel(title: String, focused: bool) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .title(title)
        .border_style(Style::default().fg(if focused {
            Color::Cyan
        } else {
            Color::DarkGray
        }))
}

fn draw_groups(frame: &mut Frame<'_>, area: Rect, state: &State) {
    let capacity = usize::from(area.height.saturating_sub(2)).max(1);
    let offset = (state.group / capacity) * capacity;
    let items = std::iter::once("Todas las pistas")
        .chain(state.groups.iter().map(|(_, name)| name.as_str()))
        .skip(offset)
        .take(capacity)
        .map(|name| ListItem::new(safe_text(name)))
        .collect::<Vec<_>>();
    let list = List::new(items)
        .block(panel(
            format!(" {} ", state.browse.label()),
            state.group_focused,
        ))
        .highlight_symbol("› ")
        .highlight_style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        );
    frame.render_stateful_widget(
        list,
        area,
        &mut ListState::default().with_selected(Some(state.group - offset)),
    );
}

fn draw_tracks(frame: &mut Frame<'_>, area: Rect, state: &State) {
    let frame_block = panel(
        format!(
            " Pistas ({}/{}) ",
            state.selected.map_or(0, |n| n + 1),
            state.visible.len()
        ),
        !state.group_focused,
    );
    if state.visible.is_empty() {
        frame.render_widget(
            Paragraph::new(if state.filter.is_empty() {
                "Sin pistas en esta vista. Para importar música, usá `nixomusic scan <carpeta>`."
            } else {
                "No hay pistas que coincidan con el filtro."
            })
            .wrap(Wrap { trim: true })
            .block(frame_block),
            area,
        );
    } else {
        let capacity = usize::from(area.height.saturating_sub(2)).max(1);
        let selected = state.selected.unwrap_or_default();
        let start = (selected / capacity) * capacity;
        let items = state
            .visible
            .iter()
            .skip(start)
            .take(capacity)
            .map(|&index| {
                let track = &state.tracks[index];
                ListItem::new(format!(
                    "{} · {}",
                    safe_text(&track.title),
                    safe_text(&track.artists.join(", ")),
                ))
            })
            .collect::<Vec<_>>();
        let list = List::new(items)
            .block(frame_block)
            .highlight_symbol("› ")
            .highlight_style(Style::default().fg(Color::Cyan).add_modifier(
                if state.group_focused {
                    Modifier::BOLD
                } else {
                    Modifier::REVERSED
                },
            ));
        frame.render_stateful_widget(
            list,
            area,
            &mut ListState::default().with_selected(Some(selected - start)),
        );
    }
}

fn draw_preview(frame: &mut Frame<'_>, area: Rect, state: &State) {
    let lines = state.selected_track().map_or_else(
        || vec![Line::from("Sin pista seleccionada")],
        |track| {
            vec![
                Line::styled(
                    safe_text(&track.title),
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Line::from(""),
                Line::from(format!("Artista: {}", safe_text(&track.artists.join(", ")))),
                Line::from(format!(
                    "Álbum: {}",
                    safe_text(track.album.as_deref().unwrap_or("—"))
                )),
                Line::from(format!(
                    "Año: {}",
                    track
                        .year
                        .map_or_else(|| "—".into(), |year| year.to_string())
                )),
                Line::from(format!(
                    "Duración: {}:{:02}",
                    track.duration_secs / 60,
                    track.duration_secs % 60
                )),
            ]
        },
    );
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .block(panel(" Vista previa ".into(), false)),
        area,
    );
}

fn safe_text(text: &str) -> String {
    text.chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn preview_is_adaptive() {
        for (width, preview) in [(100, true), (70, false), (42, false)] {
            let mut terminal = Terminal::new(TestBackend::new(width, 20)).unwrap();
            terminal
                .draw(|frame| draw(frame, &State::default(), None))
                .unwrap();
            let buffer = terminal.backend().buffer();
            let drawn: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
            assert!(drawn.contains("NixoMusic"));
            assert!(drawn.contains("Pistas"));
            assert_eq!(drawn.contains("Vista previa"), preview);
        }
    }
}
