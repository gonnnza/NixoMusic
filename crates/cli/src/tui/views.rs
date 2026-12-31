use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    style::{Modifier, Style},
    widgets::{Block, Borders, Gauge, List, ListItem, ListState, Paragraph, Wrap},
};

use super::state::{State, detail_fields};

pub(super) fn draw(frame: &mut Frame<'_>, state: &State, progress: Option<(usize, usize)>) {
    let [body, status, help] = Layout::vertical([
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    if let Some(detail) = &state.details {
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
    } else if state.visible.is_empty() {
        frame.render_widget(Paragraph::new(if state.filter.is_empty() {
            "Sin pistas. Usá `nixomusic scan <carpeta>` o configurá included_paths y presioná r."
        } else {
            "No hay pistas que coincidan con el filtro."
        }).wrap(Wrap { trim: true }).block(Block::bordered().title(" NixoMusic · Biblioteca ")), body);
    } else {
        let capacity = usize::from(body.height.saturating_sub(2)).max(1);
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
                    "{} | {} | {} | {} | {}:{:02}",
                    safe_text(&track.title),
                    safe_text(&track.artists.join(", ")),
                    safe_text(track.album.as_deref().unwrap_or("—")),
                    track
                        .year
                        .map_or_else(|| "—".into(), |year| year.to_string()),
                    track.duration_secs / 60,
                    track.duration_secs % 60,
                ))
            })
            .collect::<Vec<_>>();
        let list = List::new(items)
            .block(Block::default().borders(Borders::ALL).title(format!(
                " NixoMusic · Biblioteca ({}/{}) ",
                selected + 1,
                state.visible.len()
            )))
            .highlight_symbol("> ")
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
        frame.render_stateful_widget(
            list,
            body,
            &mut ListState::default().with_selected(Some(selected - start)),
        );
    }
    if let Some(filter) = &state.draft {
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
    let hint = if state.draft.is_some() {
        "Enter aplicar · Esc cancelar"
    } else if state.details.is_some() {
        "↑/↓ desplazar · Esc volver · q salir"
    } else {
        "↑/↓ mover · / filtrar · Enter detalles · r reescanear · q salir"
    };
    frame.render_widget(Paragraph::new(hint), help);
}

fn safe_text(text: &str) -> String {
    text.chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect()
}
