use crossterm::event::KeyCode;
use nixomusic_app::playback::{Snapshot, Status};
use nixomusic_io::innertube::{COVER_SIDE, Cover, InnertubeTrack};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Gauge, List, ListItem, ListState, Paragraph, Wrap},
};
use std::sync::Arc;

use super::{
    mouse::{CoverAxis, HitMap, ListId},
    state::{
        AlbumViewState, ArtistPane, ArtistProfileState, Browse, DownloadDraft, Overlay, Search,
        State, detail_fields,
    },
    theme::{Palette, Theme},
};

pub(super) fn draw(
    frame: &mut Frame<'_>,
    state: &State,
    progress: Option<(usize, usize)>,
) -> HitMap {
    let area = frame.area();
    let palette = state.palette();
    frame.render_widget(
        Block::default().style(Style::default().fg(palette.text).bg(palette.background)),
        area,
    );
    let [header, body, playback, actions, status, help] = Layout::vertical([
        Constraint::Length(match (area.width, area.height) {
            (0..=21, 14..) => 5,
            (0..=34, 12..) => 4,
            (0..=67, 9..) => 2,
            _ => 1,
        }),
        Constraint::Min(1),
        Constraint::Length(u16::from(area.height >= 7)),
        Constraint::Length(if area.height >= 17 { 2 } else { 1 }),
        Constraint::Length(1),
        Constraint::Length(u16::from(area.height >= 8)),
    ])
    .areas(area);
    let mut hits = HitMap::new(body);
    draw_header(frame, header, state, &mut hits);
    frame.render_widget(
        Paragraph::new(playback_line(
            &state.playback,
            state.system_volume,
            palette,
            state.language,
        ))
        .style(Style::default().bg(palette.surface)),
        playback,
    );
    draw_actions(frame, actions, state, &mut hits);
    if let Some(Overlay::Themes(index)) = state.overlay {
        draw_themes(frame, body, state.theme, index, &mut hits);
    } else if let Some(Overlay::Help(offset)) = state.overlay {
        draw_help(frame, body, state, offset);
    } else if let Some(info) = &state.info_panel {
        draw_info_panel(frame, body, state, info, &mut hits);
    } else if let Some(album) = &state.album_view {
        draw_album_view(frame, body, state, album, &mut hits);
    } else if let Some(profile) = &state.artist_profile {
        draw_artist_profile(frame, body, state, profile, &mut hits);
    } else if let Some(search) = state.online_list() {
        draw_search(frame, body, state, search, &mut hits);
    } else if state.settings_open {
        let mut lines = state
            .settings
            .iter()
            .map(|(key, value)| {
                Line::from(vec![
                    Span::styled(format!("{key}: "), Style::default().fg(palette.accent)),
                    Span::raw(safe_text(value)),
                ])
            })
            .collect::<Vec<_>>();
        lines.insert(
            0,
            Line::from(format!(
                "{}: {} · 3/t",
                state.tr("Tema", "Theme"),
                state.theme.name()
            )),
        );
        lines.insert(
            1,
            Line::from(format!(
                "{}: {} · l",
                state.tr("Idioma", "Language"),
                state.language.label()
            )),
        );
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(panel(
                    palette,
                    format!(" {} ", state.tr("Ajustes", "Settings")),
                    true,
                )),
            body,
        );
    } else if state.downloads_open {
        draw_downloads(frame, body, state, &mut hits);
    } else if state.queue_open {
        draw_queue(frame, body, state, &mut hits);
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
                .block(panel(palette, " Detalles ".into(), true))
                .wrap(Wrap { trim: false })
                .scroll((state.details_offset, 0)),
            body,
        );
    } else {
        draw_browser(frame, body, state, &mut hits);
    }
    if let Some(Overlay::Themes(index)) = state.overlay {
        frame.render_widget(
            Paragraph::new(format!("Vista previa: {}", Theme::ALL[index].name()))
                .style(Style::default().fg(palette.accent)),
            status,
        );
    } else if matches!(state.overlay, Some(Overlay::Help(_))) {
        // La ayuda ocupa su propio panel; no mostrar avisos de la vista que queda detrás.
    } else if let Some((_, name)) = &state.delete_confirmation {
        frame.render_widget(
            Paragraph::new(format!("¿Eliminar «{}» del disco?", safe_text(name)))
                .style(Style::default().fg(palette.warning)),
            status,
        );
    } else if let Some(track) = &state.download_confirmation {
        let prompt = if state.message.is_empty() {
            format!("Descargar MP3: {}", safe_text(&track.title))
        } else {
            safe_text(&state.message)
        };
        frame.render_widget(
            Paragraph::new(prompt).style(Style::default().fg(palette.warning)),
            status,
        );
    } else if let Some(draft) = &state.download_draft {
        let prompt = match draft {
            DownloadDraft::Url(url) => format!("URL autorizada: {}", safe_text(url)),
            DownloadDraft::Name { name, .. } => {
                format!("Nombre (ej. pista.flac): {}", safe_text(name))
            }
        };
        frame.render_widget(Paragraph::new(prompt), status);
    } else if let Some(filter) = &state.draft {
        frame.render_widget(Paragraph::new(format!("/{}", safe_text(filter))), status);
    } else if state.search.is_none()
        && let Some((done, total)) = progress
    {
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
        frame.render_widget(
            Gauge::default()
                .gauge_style(Style::default().fg(palette.accent).bg(palette.surface))
                .ratio(fraction)
                .label(label),
            status,
        );
    } else {
        frame.render_widget(Paragraph::new(safe_text(&state.message)), status);
    }
    let hint = if matches!(state.overlay, Some(Overlay::Themes(_))) {
        state.tr(
            "↑/↓ vista previa · Enter guardar · 1–4 cambiar de vista sin guardar",
            "↑/↓ preview · Enter save · 1–4 switch view without saving",
        )
    } else if matches!(state.overlay, Some(Overlay::Help(_))) {
        state.tr("↑/↓ desplazar · Esc volver", "↑/↓ scroll · Esc back")
    } else if state.delete_confirmation.is_some() {
        state.tr("Enter eliminar · Esc cancelar", "Enter delete · Esc cancel")
    } else if state.download_confirmation.is_some() {
        state.tr(
            "Solo si tenés permiso · Enter confirmar · Esc cancelar",
            "Only if you have permission · Enter confirm · Esc cancel",
        )
    } else if state.download_draft.is_some() {
        state.tr("Enter aceptar · Esc cancelar", "Enter accept · Esc cancel")
    } else if state.info_panel.is_some() {
        state.tr(
            "↑/↓ mover · y cargar letra · Esc volver",
            "↑/↓ scroll · y load lyrics · Esc back",
        )
    } else if state.album_view.is_some() {
        state.tr("↑/↓ mover · Enter reproducir · a añadir · d descargar canción · D descargar álbum · i info · Esc volver","↑/↓ move · Enter play · a queue · d download song · D download album · i info · Esc back")
    } else if state.artist_profile.is_some() {
        state.tr("↑/↓ mover · Tab canciones/álbumes · Enter abrir/reproducir · d descargar · D todas · A discografía · i info · Esc volver","↑/↓ move · Tab songs/albums · Enter open/play · d download · D all songs · A full discography · i info · Esc back")
    } else if state.showing_recommendations() {
        state.tr(
            "Enter reproducir · a añadir · o perfil · d descargar · r actualizar",
            "Enter play · a queue · o artist profile · d download · r refresh",
        )
    } else if let Some(search) = state.online_list() {
        match search {
            Search::Editing(_) => state.tr("Enter buscar · Esc volver", "Enter search · Esc back"),
            Search::Pending(_) => state.tr("Esc volver", "Esc back"),
            Search::Complete {
                result: Ok(tracks), ..
            } if !tracks.is_empty() => state.tr(
                "↑/↓ mover · Enter reproducir · o perfil del artista · d descargar · rueda portada",
                "↑/↓ move · Enter play · o artist profile · d download · mouse wheel cover",
            ),
            Search::Complete { .. } => state.tr(
                "s buscar de nuevo · Esc volver",
                "s search again · Esc back",
            ),
        }
    } else if state.settings_open {
        state.tr(
            "s buscar · Esc volver · l idioma · Editá config.toml para más ajustes",
            "s search · Esc back · l language · Edit config.toml for more settings",
        )
    } else if state.draft.is_some() {
        state.tr("Enter aplicar · Esc cancelar", "Enter apply · Esc cancel")
    } else if state.details.is_some() {
        state.tr(
            "s buscar · ↑/↓ mover · a añadir · p reproducir · Esc volver",
            "s search · ↑/↓ move · a queue · p play · Esc back",
        )
    } else if state.downloads_open {
        state.tr("Tab/v vista canciones/álbumes/artistas · Enter reproducir · Supr eliminar · r reanudar · x pausar","Tab/v songs/albums/artists view · Enter play · Del remove · r resume · x pause")
    } else if state.queue_open {
        state.tr(
            "s buscar · j/k mover · Enter reproducir · d quitar · Espacio pausa · F12 detener",
            "s search · j/k move · Enter play · d remove · Space pause · F12 stop",
        )
    } else {
        "Rueda/↑↓ navegar · / filtrar · 5 temas · ? ayuda"
    };
    frame.render_widget(
        Paragraph::new(hint)
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(palette.muted).bg(palette.surface)),
        help,
    );
    hits
}

fn draw_search(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &State,
    search: &Search,
    hits: &mut HitMap,
) {
    let palette = state.palette();
    let block = panel(palette, " Buscar ".into(), true);
    let lines = match search {
        Search::Editing(query) => vec![
            Line::from("Escribí un artista o una canción:"),
            Line::from(format!("> {}▏", safe_text(query))),
        ],
        Search::Pending(_) if state.showing_recommendations() => {
            vec![Line::from("Buscando canciones a partir de tus descargas…")]
        }
        Search::Pending(query) => vec![Line::from(format!("Buscando «{}»…", safe_text(query)))],
        Search::Complete {
            query,
            result,
            selected,
            loading,
        } => {
            match result {
                Ok(tracks) if !tracks.is_empty() => {
                    let even = |value: u16| value.min(COVER_SIDE as u16) & !1;
                    let beside = even(
                        area.width
                            .saturating_sub(40)
                            .min(area.height.saturating_sub(3).saturating_mul(2)),
                    );
                    let below = even(
                        area.width
                            .saturating_sub(4)
                            .min(area.height.saturating_sub(9).saturating_mul(2)),
                    );
                    let (results, preview) = if beside >= 24 {
                        let side = state.cover_size.side(beside);
                        let [results, preview] =
                            Layout::horizontal([Constraint::Min(36), Constraint::Length(side + 4)])
                                .areas(area);
                        (results, Some((preview, side, beside, CoverAxis::Width)))
                    } else if below >= 20 {
                        let side = state.cover_size.side(below);
                        let [results, preview] = Layout::vertical([
                            Constraint::Min(6),
                            Constraint::Length(side / 2 + 3),
                        ])
                        .areas(area);
                        (results, Some((preview, side, below, CoverAxis::Height)))
                    } else {
                        (area, None)
                    };
                    let block = panel(
                        palette,
                        format!(
                            " {}/{}{} · {} ",
                            selected + 1,
                            tracks.len(),
                            if *loading { " · cargando…" } else { "" },
                            safe_text(query)
                        ),
                        true,
                    );
                    let rows = tracks.iter().map(|track| {
                        track_row(palette, &track.title, &track.artists, track.duration_secs)
                    });
                    let mut list_state = ListState::default().with_selected(Some(*selected));
                    let inner = block.inner(results);
                    frame.render_stateful_widget(
                        List::new(rows)
                            .block(block)
                            .highlight_symbol("› ")
                            .highlight_style(track_selection(palette)),
                        results,
                        &mut list_state,
                    );
                    hits.list(inner, ListId::Search, list_state.offset(), tracks.len());
                    if let Some((preview, side, max, axis)) = preview
                        && let Some(track) = tracks.get(*selected)
                    {
                        let cover = track
                            .thumbnail
                            .as_ref()
                            .and_then(|url| state.covers.get(url));
                        hits.inline_cover = draw_cover(
                            frame,
                            preview,
                            palette,
                            track,
                            cover,
                            usize::from(side),
                            state.native_covers,
                        );
                        let (grip, symbol) = match axis {
                            CoverAxis::Width => (
                                Rect::new(preview.x, preview.y + preview.height / 2, 1, 1),
                                "↔",
                            ),
                            CoverAxis::Height => {
                                (Rect::new(preview.right() - 3, preview.y, 1, 1), "↕")
                            }
                        };
                        frame.render_widget(
                            Paragraph::new(symbol).style(Style::default().fg(palette.accent)),
                            grip,
                        );
                        hits.cover(preview, side, max, axis);
                    }
                }
                _ => {
                    let message = match result {
                        Ok(_) if state.showing_recommendations() => {
                            "No hay recomendaciones nuevas. Pulsá r para actualizar.".into()
                        }
                        Ok(_) => "No se encontraron canciones.".into(),
                        Err(error) => safe_text(&error.to_string()),
                    };
                    frame.render_widget(
                        Paragraph::new(message)
                            .wrap(Wrap { trim: true })
                            .block(panel(palette, format!(" {} ", safe_text(query)), true)),
                        area,
                    );
                }
            }
            return;
        }
    };
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block),
        area,
    );
}

/// Relleno superior que centra verticalmente un bloque de `content_rows`
/// filas dentro de un área de `height` filas. El espacio sobrante se reparte
/// entre arriba y abajo; si no entra, no se añade relleno.
fn cover_top_pad(height: u16, content_rows: u16) -> u16 {
    height.saturating_sub(content_rows) / 2
}

/// Antepone `pad` líneas vacías para desplazar un bloque de portada.
fn with_top_padding<'a>(pad: u16, lines: Vec<Line<'a>>) -> Vec<Line<'a>> {
    let mut padded: Vec<Line<'a>> = (0..pad).map(|_| Line::from("")).collect();
    padded.extend(lines);
    padded
}

fn draw_cover(
    frame: &mut Frame<'_>,
    area: Rect,
    palette: Palette,
    track: &InnertubeTrack,
    cached: Option<&Option<Cover>>,
    side: usize,
    native: bool,
) -> Option<super::graphics::InlineCover> {
    let block = panel(palette, " Portada · rueda ".into(), false);
    let inner = block.inner(area);
    let png = cached
        .and_then(Option::as_ref)
        .and_then(|cover| cover.png.as_ref());
    let native_png = png.filter(|_| native);
    let art_lines = match cached {
        Some(Some(_)) if native_png.is_some() => vec![Line::default(); side / 2],
        Some(Some(cover)) => (0..side)
            .step_by(2)
            .map(|y| {
                Line::from(
                    (0..side)
                        .map(|x| {
                            let top = cover_pixel(&cover.cells, side, x, y);
                            let bottom = cover_pixel(&cover.cells, side, x, y + 1);
                            Span::styled("▀", Style::default().fg(top).bg(bottom))
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>(),
        None if track.thumbnail.is_some() => vec![Line::from("Cargando portada…")],
        _ => vec![Line::from("Sin portada disponible")],
    };
    let caption_lines = track
        .album
        .as_ref()
        .map(|album| vec![Line::from(safe_text(album))])
        .unwrap_or_default();
    let content_rows = (art_lines.len() + caption_lines.len()) as u16;
    let pad = cover_top_pad(inner.height, content_rows);
    let art_y = inner.y.saturating_add(pad);
    let inline = native_png.map(|png| super::graphics::InlineCover {
        area: Rect::new(
            inner.x + inner.width.saturating_sub(side as u16) / 2,
            art_y,
            side as u16,
            side as u16 / 2,
        ),
        png: Arc::clone(png),
    });
    let mut lines = with_top_padding(pad, art_lines);
    lines.extend(caption_lines);
    frame.render_widget(Paragraph::new(lines).centered().block(block), area);
    inline
}

fn cover_pixel(cells: &[[u8; 3]], side: usize, x: usize, y: usize) -> Color {
    let [mut r, mut g, mut b] = [0u32; 3];
    let mut count = 0;
    for sy in y * COVER_SIDE / side..(y + 1) * COVER_SIDE / side {
        for sx in x * COVER_SIDE / side..(x + 1) * COVER_SIDE / side {
            let [red, green, blue] = cells[sy * COVER_SIDE + sx];
            r += u32::from(red);
            g += u32::from(green);
            b += u32::from(blue);
            count += 1;
        }
    }
    Color::Rgb((r / count) as u8, (g / count) as u8, (b / count) as u8)
}

fn draw_themes(frame: &mut Frame<'_>, area: Rect, saved: Theme, index: usize, hits: &mut HitMap) {
    let preview = Theme::ALL[index].palette();
    let rows = Theme::ALL.into_iter().map(|theme| {
        let palette = theme.palette();
        let mut spans = [
            palette.accent,
            palette.success,
            palette.warning,
            palette.error,
        ]
        .into_iter()
        .map(|color| Span::styled("■ ", Style::default().fg(color)))
        .collect::<Vec<_>>();
        spans.push(Span::raw(theme.name()));
        if theme == saved {
            spans.push(Span::styled(
                " · guardado",
                Style::default().fg(preview.muted),
            ));
        }
        ListItem::new(Line::from(spans))
    });
    let mut list_state = ListState::default().with_selected(Some(index));
    let block = panel(preview, " Temas ".into(), true);
    let inner = block.inner(area);
    frame.render_stateful_widget(
        List::new(rows)
            .block(block)
            .highlight_symbol("› ")
            .highlight_style(preview.selection()),
        area,
        &mut list_state,
    );
    hits.list(inner, ListId::Themes, list_state.offset(), Theme::ALL.len());
}

const HELP_ROWS_ES: &[(&str, &str)] = &[
    (
        "s · 1 · 2 · 3 · 4",
        "Buscar · Recomendadas · Descargas · Temas · Ajustes",
    ),
    ("F2 · F3 · F4", "Artistas · Álbumes · Cola"),
    ("3 / t · b en Ajustes", "Temas · Biblioteca local"),
    ("F7 / F9 / Espacio", "Pausar o reanudar"),
    (
        "m · z",
        "Modo de reproducción · Activar o desactivar el aleatorio",
    ),
    (
        "F5 · F6 · F8",
        "Anterior · Detener · Siguiente (también Fn si la terminal lo recibe)",
    ),
    (
        "↑/↓ · PgUp/PgDn · Inicio/Fin",
        "Mover · Saltar página · Ir al extremo",
    ),
    (
        "←/→ · / · r",
        "Cambiar panel · Filtrar biblioteca · Escanear",
    ),
    (
        "Enter / p · a · d · o",
        "Reproducir o abrir · Añadir a cola · Descargar · Perfil del artista",
    ),
    (
        "Tab en perfil/descargas",
        "Cambiar entre canciones/álbumes o vista de descargas",
    ),
    (
        "D / A en perfil",
        "Descargar todas las canciones / toda la discografía",
    ),
    ("Supr en Descargas", "Eliminar la descarga seleccionada"),
    (
        "Ratón sobre la portada",
        "Clic: expandir/reducir · Rueda o arrastrar borde: ajustar",
    ),
    ("- / . · Esc · q", "Volumen de la app · Volver · Salir"),
];
const HELP_ROWS_EN: &[(&str, &str)] = &[
    (
        "s · 1 · 2 · 3 · 4",
        "Search · Recommended · Downloads · Themes · Settings",
    ),
    ("F2 · F3 · F4", "Artists · Albums · Queue"),
    ("3 / t · b in Settings", "Themes · Local library"),
    ("l in Settings", "Change language (Español/English)"),
    ("F7 / F9 / Space", "Play/Pause"),
    ("m · z", "Playback mode · Toggle shuffle"),
    ("F5 · F6 · F8", "Previous · Stop · Next"),
    (
        "↑/↓ · PgUp/PgDn · Home/End",
        "Move · Page jump · Go to edge",
    ),
    ("←/→ · / · r", "Switch panel · Filter library · Scan"),
    (
        "Enter / p · a · d · o",
        "Play/open · Add to queue · Download · Artist profile",
    ),
    (
        "Tab in profile/downloads",
        "Switch songs/albums or downloads view",
    ),
    ("D / A in profile", "Download all songs / full discography"),
    ("Del in Downloads", "Remove selected download"),
    (
        "Mouse on cover",
        "Click: expand/shrink · Wheel/drag edge: resize",
    ),
    ("- / . · Esc · q", "App volume · Back · Quit"),
];
pub(super) fn help_rows(lang: super::i18n::Language) -> &'static [(&'static str, &'static str)] {
    match lang {
        super::i18n::Language::Es => HELP_ROWS_ES,
        super::i18n::Language::En => HELP_ROWS_EN,
    }
}
pub(super) const HELP_ROWS: &[(&str, &str)] = HELP_ROWS_ES;

fn draw_help(frame: &mut Frame<'_>, area: Rect, state: &State, offset: u16) {
    let palette = state.palette();
    let rows = help_rows(state.language);
    let lines = rows
        .iter()
        .copied()
        .skip(usize::from(offset))
        .map(|(shortcut, action)| {
            Line::from(vec![
                Span::styled(format!("{shortcut}  "), Style::default().fg(palette.accent)),
                Span::raw(action),
            ])
        })
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: true }).block(panel(
            palette,
            format!(" {} ", state.tr("Atajos", "Shortcuts")),
            true,
        )),
        area,
    );
}

fn draw_header(frame: &mut Frame<'_>, area: Rect, state: &State, hits: &mut HitMap) {
    let active = if state.search.is_some() {
        's'
    } else if state.showing_recommendations() {
        '1'
    } else if state.downloads_open {
        '2'
    } else if matches!(state.overlay, Some(Overlay::Themes(_))) {
        '3'
    } else if state.settings_open {
        '4'
    } else {
        '\0'
    };
    let items: [(&str, KeyCode, bool); 5] = [
        (
            state.tr("S. Buscar", "S. Search"),
            KeyCode::Char('s'),
            active == 's',
        ),
        (
            state.tr("1. Recomendadas", "1. Recommended"),
            KeyCode::Char('1'),
            active == '1',
        ),
        (
            state.tr("2. Descargas", "2. Downloads"),
            KeyCode::Char('2'),
            active == '2',
        ),
        (
            state.tr("3. Temas", "3. Themes"),
            KeyCode::Char('3'),
            active == '3',
        ),
        (
            state.tr("4. Ajustes", "4. Settings"),
            KeyCode::Char('4'),
            active == '4',
        ),
    ];
    draw_buttons(frame, area, state.palette(), hits, items.into_iter());
}

fn draw_actions(frame: &mut Frame<'_>, area: Rect, state: &State, hits: &mut HitMap) {
    // Text labels avoid missing glyphs and inconsistent emoji widths across terminals.
    let confirm = [
        (state.tr("Aceptar", "OK"), KeyCode::Enter),
        (state.tr("Cancelar", "Cancel"), KeyCode::Esc),
    ];
    let back = [(state.tr("Volver", "Back"), KeyCode::Esc)];
    let (contextual, modal): (&[(&str, KeyCode)], bool) = if state.overlay.is_some() {
        if matches!(state.overlay, Some(Overlay::Themes(_))) {
            (
                &[("Guardar tema", KeyCode::Enter), ("Cancelar", KeyCode::Esc)],
                true,
            )
        } else {
            (&back, true)
        }
    } else if state.delete_confirmation.is_some() {
        (
            &[("Sí, eliminar", KeyCode::Enter), ("Cancelar", KeyCode::Esc)],
            true,
        )
    } else if state.download_confirmation.is_some()
        || state.download_draft.is_some()
        || state.draft.is_some()
    {
        (&confirm, true)
    } else if let Some(search) = state.online_list() {
        match search {
            Search::Editing(_) => (
                &[
                    (state.tr("Buscar", "Search"), KeyCode::Enter),
                    (state.tr("Cancelar", "Cancel"), KeyCode::Esc),
                ],
                true,
            ),
            Search::Pending(_) => (&back, false),
            Search::Complete {
                result: Ok(tracks), ..
            } if !tracks.is_empty() => (
                &[
                    (state.tr("Reproducir", "Play"), KeyCode::Enter),
                    (state.tr("Añadir", "Add"), KeyCode::Char('a')),
                    (
                        state.tr("Perfil artista", "Artist profile"),
                        KeyCode::Char('o'),
                    ),
                    (state.tr("Descargar", "Download"), KeyCode::Char('d')),
                ],
                false,
            ),
            Search::Complete { .. } if state.showing_recommendations() => (
                &[(state.tr("Actualizar", "Refresh"), KeyCode::Char('r'))],
                false,
            ),
            Search::Complete { .. } => (
                &[(state.tr("Otra búsqueda", "New search"), KeyCode::Char('s'))],
                false,
            ),
        }
    } else if state.downloads_open {
        (
            &[
                (state.tr("Eliminar", "Delete"), KeyCode::Delete),
                (state.tr("Reproducir", "Play"), KeyCode::Enter),
                (state.tr("Añadir URL", "Add URL"), KeyCode::Char('a')),
                (state.tr("Iniciar", "Start"), KeyCode::Char('r')),
                (
                    state.tr("Pausar descarga", "Pause download"),
                    KeyCode::Char('x'),
                ),
            ],
            false,
        )
    } else if state.settings_open {
        (
            &[(
                state.tr("Biblioteca local", "Local library"),
                KeyCode::Char('b'),
            )],
            false,
        )
    } else if state.queue_open {
        (
            &[
                (state.tr("Reproducir", "Play"), KeyCode::Enter),
                (
                    state.tr("Quitar de cola", "Remove from queue"),
                    KeyCode::Delete,
                ),
            ],
            false,
        )
    } else if state.details.is_some() {
        (
            &[
                (state.tr("Reproducir", "Play"), KeyCode::Char('p')),
                (state.tr("Volver", "Back"), KeyCode::Esc),
            ],
            false,
        )
    } else {
        (
            &[
                (state.tr("Reproducir", "Play"), KeyCode::Char('p')),
                (state.tr("Añadir", "Add"), KeyCode::Char('a')),
                (state.tr("Filtrar", "Filter"), KeyCode::Char('/')),
                (state.tr("Artistas", "Artists"), KeyCode::F(2)),
                (state.tr("Álbumes", "Albums"), KeyCode::F(3)),
            ],
            false,
        )
    };
    let toggle = if matches!(state.playback.status, Status::Playing | Status::Buffering) {
        state.tr("Pausar", "Pause")
    } else {
        state.tr("Continuar", "Play")
    };
    let queue = format!(
        "{} ({})",
        state.tr("Cola", "Queue"),
        state.playback.queue.len()
    );
    let mode = format!(
        "{}: {}",
        state.tr("Modo", "Mode"),
        match state.playback.mode {
            nixomusic_app::playback::PlaybackMode::Single => state.tr("Una", "Single"),
            nixomusic_app::playback::PlaybackMode::Playlist => state.tr("Lista", "Playlist"),
            nixomusic_app::playback::PlaybackMode::Autoplay => state.tr("Continua", "Autoplay"),
        }
    );
    let shuffle = if state.playback.shuffle {
        state.tr("Azar: sí", "Shuffle: on")
    } else {
        state.tr("Azar: no", "Shuffle: off")
    };
    let shared = [
        (toggle, KeyCode::F(7)),
        (mode.as_str(), KeyCode::Char('m')),
        (shuffle, KeyCode::Char('z')),
        (queue.as_str(), KeyCode::F(4)),
        (state.tr("Temas", "Themes"), KeyCode::Char('3')),
        (state.tr("Anterior", "Prev"), KeyCode::F(5)),
        (state.tr("Siguiente", "Next"), KeyCode::F(8)),
        (state.tr("Detener", "Stop"), KeyCode::F(6)),
        (state.tr("Ayuda", "Help"), KeyCode::Char('?')),
    ];
    draw_buttons(
        frame,
        area,
        state.palette(),
        hits,
        contextual
            .iter()
            .chain(shared.iter().take(if modal { 0 } else { shared.len() }))
            .map(|&(label, key)| (label, key, false)),
    );
}

fn draw_buttons<'a>(
    frame: &mut Frame<'_>,
    area: Rect,
    palette: Palette,
    hits: &mut HitMap,
    buttons: impl IntoIterator<Item = (&'a str, KeyCode, bool)>,
) {
    let mut lines = vec![Vec::new(); usize::from(area.height)];
    let mut row = 0;
    let mut col = 0;
    for (label, key, active) in buttons {
        let style = if active {
            palette.tab()
        } else {
            Style::default().fg(palette.text).bg(palette.surface)
        };
        let span = Span::styled(format!(" {label} "), style);
        let width = span.width() as u16;
        if width > area.width {
            continue;
        }
        let gap = u16::from(col > 0);
        if col + gap + width > area.width {
            row += 1;
            col = 0;
        }
        if row >= area.height {
            break;
        }
        let line = &mut lines[usize::from(row)];
        if col > 0 {
            line.push(Span::raw(" "));
            col += 1;
        }
        hits.button(Rect::new(area.x + col, area.y + row, width, 1), key);
        line.push(span);
        col += width;
    }
    frame.render_widget(
        Paragraph::new(lines.into_iter().map(Line::from).collect::<Vec<_>>()),
        area,
    );
}

fn draw_info_panel(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &State,
    info: &super::state::InfoPanel,
    hits: &mut HitMap,
) {
    let palette = state.palette();
    let block = panel(
        palette,
        format!(" {} ", state.tr("Detalle de canción", "Song details")),
        true,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height < 6 || inner.width < 20 {
        return;
    }

    let (left, right) = if inner.width >= 70 {
        let cols = Layout::horizontal([Constraint::Length(34), Constraint::Min(30)]).split(inner);
        (Some(cols[0]), cols[1])
    } else {
        (None, inner)
    };

    if let Some(left) = left {
        let cover_url = info.thumbnail.as_deref();
        let cached = cover_url.and_then(|u| state.covers.get(u));
        let cover_side = (left
            .width
            .saturating_sub(2)
            .min(left.height.saturating_sub(6).saturating_mul(2))
            as usize)
            .min(COVER_SIDE);
        let side = cover_side - (cover_side % 2);
        let png = cached.and_then(Option::as_ref).and_then(|c| c.png.as_ref());
        let native_png = png.filter(|_| state.native_covers);
        let art_lines = match cached {
            Some(Some(_)) if native_png.is_some() => {
                (0..(side / 2)).map(|_| Line::from("")).collect::<Vec<_>>()
            }
            Some(Some(cover)) if side >= 8 => (0..side)
                .step_by(2)
                .map(|y| {
                    let mut spans = Vec::new();
                    for x in 0..side {
                        let top = cover_pixel(&cover.cells, side, x, y);
                        let bottom = cover_pixel(&cover.cells, side, x, y + 1);
                        spans.push(Span::styled("▀", Style::default().fg(top).bg(bottom)));
                    }
                    Line::from(spans)
                })
                .collect::<Vec<_>>(),
            Some(Some(_)) => vec![Line::from(state.tr("Portada", "Cover"))],
            Some(None) => vec![Line::from(state.tr("Sin portada", "No cover"))],
            None => vec![Line::from(if cover_url.is_some() {
                state.tr("Cargando portada…", "Loading cover…")
            } else {
                state.tr("Sin portada", "No cover")
            })],
        };
        let pad = cover_top_pad(left.height, art_lines.len() as u16);
        let art_y = left.y.saturating_add(pad);
        let inline = native_png.map(|png| super::graphics::InlineCover {
            area: Rect::new(
                left.x + left.width.saturating_sub(side as u16) / 2,
                art_y,
                side as u16,
                side as u16 / 2,
            ),
            png: Arc::clone(png),
        });
        let lines = with_top_padding(pad, art_lines);
        frame.render_widget(
            Paragraph::new(lines),
            Rect::new(left.x, left.y, left.width, left.height),
        );
        hits.inline_cover = inline;
    }

    let parts = Layout::vertical([Constraint::Length(6), Constraint::Min(3)]).split(right);
    let header_area = parts[0];
    let body_area = parts[1];

    let title = info
        .lines
        .iter()
        .find(|(k, _)| k == state.tr("Título", "Title"))
        .map(|(_, v)| v.as_str())
        .unwrap_or(&info.title);
    let artists = info
        .lines
        .iter()
        .find(|(k, _)| k == state.tr("Artistas", "Artists"))
        .map(|(_, v)| v.as_str())
        .unwrap_or("");
    let album = info
        .lines
        .iter()
        .find(|(k, _)| k == state.tr("Álbum", "Album"))
        .map(|(_, v)| v.as_str());
    let duration = info
        .lines
        .iter()
        .find(|(k, _)| k == state.tr("Duración", "Duration"))
        .map(|(_, v)| v.as_str());

    let mut header = Vec::new();
    header.push(Line::from(Span::styled(
        safe_text(title),
        Style::default()
            .fg(palette.text)
            .add_modifier(Modifier::BOLD),
    )));
    header.push(Line::from(Span::styled(
        safe_text(artists),
        Style::default().fg(palette.accent),
    )));
    let mut meta = Vec::new();
    if let Some(album) = album {
        meta.push(format!("{}: {}", state.tr("Álbum", "Album"), album));
    }
    if let Some(d) = duration {
        meta.push(format!("{}: {}", state.tr("Duración", "Duration"), d));
    }
    if !meta.is_empty() {
        header.push(Line::from(Span::styled(
            safe_text(&meta.join("  ·  ")),
            Style::default().fg(palette.muted),
        )));
    }
    header.push(Line::from(""));
    header.push(Line::from(vec![
        Span::styled("♪ ", Style::default().fg(palette.success)),
        Span::styled(
            state.tr("Letra", "Lyrics"),
            Style::default()
                .fg(palette.text)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    frame.render_widget(
        Paragraph::new(header).wrap(Wrap { trim: true }),
        header_area,
    );

    let mut lyrics: Vec<Line> = Vec::new();
    if info.lyrics_loading {
        lyrics.push(Line::from(Span::styled(
            state.tr("Cargando letra…", "Loading lyrics…"),
            Style::default().fg(palette.warning),
        )));
    } else {
        match &info.lyrics {
            Some(Ok(text)) => {
                for line in text.lines() {
                    let line = line.trim_end();
                    if line.is_empty() {
                        lyrics.push(Line::from(""));
                    } else {
                        lyrics.push(Line::from(Span::styled(
                            safe_text(line),
                            Style::default().fg(palette.text),
                        )));
                    }
                }
            }
            Some(Err(err)) => lyrics.push(Line::from(Span::styled(
                safe_text(err),
                Style::default().fg(palette.muted),
            ))),
            None => lyrics.push(Line::from(Span::styled(
                state.tr(
                    "La letra aparece acá cuando esté disponible.",
                    "Lyrics will appear here when available.",
                ),
                Style::default().fg(palette.muted),
            ))),
        }
    }
    frame.render_widget(
        Paragraph::new(lyrics)
            .wrap(Wrap { trim: false })
            .scroll((info.offset, 0))
            .block(panel(
                palette,
                format!(" {} ", state.tr("Letra", "Lyrics")),
                false,
            )),
        body_area,
    );
}

fn draw_album_view(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &State,
    view: &AlbumViewState,
    hits: &mut HitMap,
) {
    let palette = state.palette();
    match view {
        AlbumViewState::Loading(album) => {
            frame.render_widget(
                Paragraph::new(format!("Cargando álbum {}…", safe_text(&album.title)))
                    .wrap(Wrap { trim: true })
                    .block(panel(palette, " Álbum ".into(), true)),
                area,
            );
        }
        AlbumViewState::Failed { album, error } => {
            frame.render_widget(
                Paragraph::new(format!(
                    "No se pudo cargar «{}»: {}",
                    safe_text(&album.title),
                    safe_text(&error.to_string())
                ))
                .wrap(Wrap { trim: true })
                .block(panel(palette, " Álbum ".into(), true)),
                area,
            );
        }
        AlbumViewState::Ready {
            album,
            tracks,
            selected,
        } => {
            let (left, right) = if area.width >= 70 {
                let cols =
                    Layout::horizontal([Constraint::Length(34), Constraint::Min(30)]).split(area);
                (cols[0], cols[1])
            } else {
                let rows =
                    Layout::vertical([Constraint::Length(10), Constraint::Min(5)]).split(area);
                (rows[0], rows[1])
            };
            let cover_url = album.thumbnail.as_deref();
            let cached = cover_url.and_then(|u| state.covers.get(u));
            let block = panel(palette, format!(" {} ", safe_text(&album.title)), false);
            let inner = block.inner(left);
            let side = (inner
                .width
                .saturating_sub(2)
                .min(inner.height.saturating_sub(4).saturating_mul(2))
                as usize)
                .min(COVER_SIDE);
            let side = side - (side % 2);
            let png = cached.and_then(Option::as_ref).and_then(|c| c.png.as_ref());
            let native_png = png.filter(|_| state.native_covers);
            let art_lines = match cached {
                Some(Some(_)) if native_png.is_some() => {
                    (0..(side / 2)).map(|_| Line::from("")).collect::<Vec<_>>()
                }
                Some(Some(cover)) if side >= 8 => (0..side)
                    .step_by(2)
                    .map(|y| {
                        let mut spans = Vec::new();
                        for x in 0..side {
                            let top = cover_pixel(&cover.cells, side, x, y);
                            let bottom = cover_pixel(&cover.cells, side, x, y + 1);
                            spans.push(Span::styled("▀", Style::default().fg(top).bg(bottom)));
                        }
                        Line::from(spans)
                    })
                    .collect::<Vec<_>>(),
                Some(Some(_)) => Vec::new(),
                Some(None) => vec![Line::from(state.tr("Sin portada", "No cover"))],
                None => vec![Line::from(if cover_url.is_some() {
                    state.tr("Cargando portada…", "Loading cover…")
                } else {
                    state.tr("Sin portada", "No cover")
                })],
            };
            let caption_lines = vec![
                Line::from(Span::styled(
                    safe_text(&album.artist),
                    Style::default().fg(palette.muted),
                )),
                Line::from(Span::styled(
                    format!("{} {}", tracks.len(), state.tr("canciones", "songs")),
                    Style::default().fg(palette.muted),
                )),
            ];
            let content_rows = (art_lines.len() + caption_lines.len()) as u16;
            let pad = cover_top_pad(inner.height, content_rows);
            let art_y = inner.y.saturating_add(pad);
            let inline = native_png.map(|png| super::graphics::InlineCover {
                area: Rect::new(
                    inner.x + inner.width.saturating_sub(side as u16) / 2,
                    art_y,
                    side as u16,
                    side as u16 / 2,
                ),
                png: Arc::clone(png),
            });
            let mut lines = with_top_padding(pad, art_lines);
            lines.extend(caption_lines);
            frame.render_widget(Paragraph::new(lines).block(block), left);
            hits.inline_cover = inline;

            let rows = tracks
                .iter()
                .map(|t| track_row(palette, &t.title, &t.artists, t.duration_secs))
                .collect::<Vec<_>>();
            let mut list_state = ListState::default().with_selected(
                (!tracks.is_empty()).then_some((*selected).min(tracks.len().saturating_sub(1))),
            );
            let list_block = panel(
                palette,
                format!(" {} ", state.tr("Canciones del álbum", "Album songs")),
                true,
            );
            let list_inner = list_block.inner(right);
            frame.render_stateful_widget(
                List::new(rows)
                    .block(list_block)
                    .highlight_symbol("› ")
                    .highlight_style(track_selection(palette)),
                right,
                &mut list_state,
            );
            hits.list(
                list_inner,
                ListId::AlbumSongs,
                list_state.offset(),
                tracks.len(),
            );
        }
    }
}

fn draw_artist_profile(
    frame: &mut Frame<'_>,
    area: Rect,
    _state: &State,
    profile: &ArtistProfileState,
    hits: &mut HitMap,
) {
    let palette = _state.palette();
    match profile {
        ArtistProfileState::Loading(artist) => {
            frame.render_widget(
                Paragraph::new(format!("Cargando perfil de {}…", safe_text(&artist.name)))
                    .wrap(Wrap { trim: true })
                    .block(panel(palette, " Artista ".into(), true)),
                area,
            );
        }
        ArtistProfileState::Failed { artist, error } => {
            frame.render_widget(
                Paragraph::new(format!(
                    "No se pudo cargar «{}»: {}",
                    safe_text(&artist.name),
                    safe_text(&error.to_string())
                ))
                .wrap(Wrap { trim: true })
                .block(panel(palette, " Artista ".into(), true)),
                area,
            );
        }
        ArtistProfileState::Ready {
            profile,
            pane,
            song,
            album,
        } => {
            let [left, right] =
                Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)])
                    .areas(area);
            let song_title = format!(
                " Canciones ({}){} ",
                profile.songs.len(),
                if *pane == ArtistPane::Songs {
                    " · activa"
                } else {
                    ""
                }
            );
            let album_title = format!(
                " Álbumes ({}){} ",
                profile.albums.len(),
                if *pane == ArtistPane::Albums {
                    " · activa"
                } else {
                    ""
                }
            );
            let song_rows = profile
                .songs
                .iter()
                .map(|t| track_row(palette, &t.title, &t.artists, t.duration_secs))
                .collect::<Vec<_>>();
            let mut song_state = ListState::default().with_selected(
                (!profile.songs.is_empty())
                    .then_some((*song).min(profile.songs.len().saturating_sub(1))),
            );
            let song_block = panel(palette, song_title, *pane == ArtistPane::Songs);
            let song_inner = song_block.inner(left);
            frame.render_stateful_widget(
                List::new(song_rows)
                    .block(song_block)
                    .highlight_symbol("› ")
                    .highlight_style(track_selection(palette)),
                left,
                &mut song_state,
            );
            hits.list(
                song_inner,
                ListId::ArtistSongs,
                song_state.offset(),
                profile.songs.len(),
            );

            let album_rows = profile
                .albums
                .iter()
                .map(|a| {
                    ListItem::new(Line::from(vec![
                        Span::styled(safe_text(&a.title), Style::default().fg(palette.text)),
                        Span::styled(
                            format!(" · {}", safe_text(&a.artist)),
                            Style::default().fg(palette.muted),
                        ),
                    ]))
                })
                .collect::<Vec<_>>();
            let mut album_state = ListState::default().with_selected(
                (!profile.albums.is_empty())
                    .then_some((*album).min(profile.albums.len().saturating_sub(1))),
            );
            let album_block = panel(palette, album_title, *pane == ArtistPane::Albums);
            let album_inner = album_block.inner(right);
            frame.render_stateful_widget(
                List::new(album_rows)
                    .block(album_block)
                    .highlight_symbol("› ")
                    .highlight_style(track_selection(palette)),
                right,
                &mut album_state,
            );
            hits.list(
                album_inner,
                ListId::ArtistAlbums,
                album_state.offset(),
                profile.albums.len(),
            );
        }
    }
}

fn draw_downloads(frame: &mut Frame<'_>, area: Rect, state: &State, hits: &mut HitMap) {
    let palette = state.palette();
    let title = format!(" Descargas · {} ", state.download_view.label());
    let block = panel(palette, title, true);
    let rows_data = state.download_rows();
    if rows_data.is_empty() {
        frame.render_widget(
            Paragraph::new("Sin descargas. Con 3 buscá una canción y usá d para descargarla. Con a podés añadir una URL directa.")
                .wrap(Wrap { trim: true })
                .block(block),
            area,
        );
        return;
    }
    let capacity = usize::from(area.height.saturating_sub(2)).max(1);
    let current = state
        .download_selection
        .min(rows_data.len().saturating_sub(1));
    let start = current / capacity * capacity;
    let rows = rows_data
        .iter()
        .skip(start)
        .take(capacity)
        .map(|item| {
            let status = match item.state.as_str() {
                "queued" => "En cola",
                "running" => "En curso",
                "paused" => "Pausada",
                "complete" => "Completa",
                "failed" => "Falló",
                _ => "Desconocido",
            };
            let error = item
                .error
                .as_deref()
                .map_or_else(String::new, |error| format!(" · {}", safe_text(error)));
            let color = match item.state.as_str() {
                "complete" => palette.success,
                "failed" => palette.error,
                "running" | "paused" => palette.warning,
                _ => palette.muted,
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!("{status} · "), Style::default().fg(color)),
                Span::raw(format!("{}{error}", safe_text(&item.label))),
            ]))
        })
        .collect::<Vec<_>>();
    let inner = block.inner(area);
    let mut list_state = ListState::default().with_selected(Some(current - start));
    frame.render_stateful_widget(
        List::new(rows)
            .block(block)
            .highlight_symbol("› ")
            .highlight_style(palette.selection()),
        area,
        &mut list_state,
    );
    hits.list(
        inner,
        ListId::Downloads,
        start + list_state.offset(),
        rows_data.len(),
    );
}

fn playback_line(
    snapshot: &Snapshot,
    system_volume: Option<super::system_volume::Volume>,
    palette: Palette,
    lang: super::i18n::Language,
) -> Line<'static> {
    use super::i18n::tr;
    let (status, color) = if snapshot.autoplay_request.is_some() {
        (
            tr(lang, "Buscando más música…", "Finding more music…"),
            palette.warning,
        )
    } else {
        match snapshot.status {
            Status::Buffering => (
                tr(lang, "Cargando audio…", "Loading audio…"),
                palette.warning,
            ),
            Status::Playing => (tr(lang, "Reproduciendo", "Playing"), palette.success),
            Status::Paused => (tr(lang, "En pausa", "Paused"), palette.warning),
            Status::Retrying => (tr(lang, "Reintentando…", "Retrying…"), palette.warning),
            Status::Stopped => (tr(lang, "Detenido", "Stopped"), palette.muted),
            Status::Failed => (tr(lang, "Error de audio", "Audio error"), palette.error),
        }
    };
    let track = snapshot.current.and_then(|index| snapshot.queue.get(index));
    let track_summary = track.map_or_else(String::new, |entry| {
        let total = if entry.duration_secs == 0 {
            "—".into()
        } else {
            clock(u64::from(entry.duration_secs))
        };
        format!(
            " · {} / {total} · {}",
            clock(snapshot.position),
            safe_text(&entry.title)
        )
    });
    let volume = u32::from(snapshot.volume);
    let muted = snapshot.volume == 0;
    let mute_label = if muted { " (silenciado)" } else { "" };
    let mode = match snapshot.mode {
        nixomusic_app::playback::PlaybackMode::Single => tr(lang, "Una", "Single"),
        nixomusic_app::playback::PlaybackMode::Playlist => tr(lang, "Lista", "Playlist"),
        nixomusic_app::playback::PlaybackMode::Autoplay => tr(lang, "Continua", "Autoplay"),
    };
    let shuffle = if snapshot.shuffle {
        tr(lang, " · Azar", " · Shuffle")
    } else {
        ""
    };
    Line::from(vec![
        Span::styled(
            format!(" {status}"),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            " · Vol {volume}%{mute_label} · {mode}{shuffle}{track_summary}"
        )),
    ])
}

fn clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn track_row(
    palette: Palette,
    title: &str,
    artists: &[String],
    duration: Option<u64>,
) -> ListItem<'static> {
    let time = duration
        .filter(|&seconds| seconds != 0)
        .map_or_else(|| "—".into(), clock);
    let mut spans = vec![
        Span::styled(format!("{time:>5}  "), Style::default().fg(palette.success)),
        Span::styled(safe_text(title), Style::default().fg(palette.text)),
    ];
    if !artists.is_empty() {
        spans.push(Span::styled(
            format!(" · {}", safe_text(&artists.join(", "))),
            Style::default().fg(palette.accent),
        ));
    }
    ListItem::new(Line::from(spans))
}

fn track_selection(palette: Palette) -> Style {
    // No reemplazar el primer plano: artista y duración conservan sus colores.
    Style::default()
        .bg(palette.surface)
        .add_modifier(Modifier::BOLD)
}

fn draw_queue(frame: &mut Frame<'_>, area: Rect, state: &State, hits: &mut HitMap) {
    let palette = state.palette();
    let block = panel(palette, " Cola de esta sesión ".into(), true);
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
            ListItem::new(Line::from(vec![
                Span::raw(format!(
                    "{active} {}. {} · ",
                    index + 1,
                    safe_text(&entry.title)
                )),
                Span::styled(
                    clock(u64::from(entry.duration_secs)),
                    Style::default().fg(palette.success),
                ),
            ]))
        })
        .collect::<Vec<_>>();
    let inner = block.inner(area);
    let mut list_state = ListState::default().with_selected(Some(selected - start));
    frame.render_stateful_widget(
        List::new(rows)
            .block(block)
            .highlight_symbol("› ")
            .highlight_style(track_selection(palette)),
        area,
        &mut list_state,
    );
    hits.list(
        inner,
        ListId::Queue,
        start + list_state.offset(),
        state.playback.queue.len(),
    );
}

fn draw_browser(frame: &mut Frame<'_>, area: Rect, state: &State, hits: &mut HitMap) {
    if state.browse == Browse::Tracks {
        if area.width >= 90 {
            let [tracks, preview] =
                Layout::horizontal([Constraint::Percentage(68), Constraint::Percentage(32)])
                    .areas(area);
            draw_tracks(frame, tracks, state, hits);
            draw_preview(frame, preview, state);
        } else {
            draw_tracks(frame, area, state, hits);
        }
    } else if area.width >= 90 {
        let [groups, tracks, preview] = Layout::horizontal([
            Constraint::Percentage(24),
            Constraint::Percentage(46),
            Constraint::Percentage(30),
        ])
        .areas(area);
        draw_groups(frame, groups, state, hits);
        draw_tracks(frame, tracks, state, hits);
        draw_preview(frame, preview, state);
    } else if area.width >= 60 {
        let [groups, tracks] =
            Layout::horizontal([Constraint::Percentage(32), Constraint::Percentage(68)])
                .areas(area);
        draw_groups(frame, groups, state, hits);
        draw_tracks(frame, tracks, state, hits);
    } else if state.group_focused {
        draw_groups(frame, area, state, hits);
    } else {
        draw_tracks(frame, area, state, hits);
    }
}

fn panel(palette: Palette, title: String, focused: bool) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .title(title)
        .title_style(Style::default().fg(if focused {
            palette.accent
        } else {
            palette.muted
        }))
        .border_style(Style::default().fg(if focused {
            palette.accent
        } else {
            palette.border
        }))
}

fn draw_groups(frame: &mut Frame<'_>, area: Rect, state: &State, hits: &mut HitMap) {
    let palette = state.palette();
    let capacity = usize::from(area.height.saturating_sub(2)).max(1);
    let offset = (state.group / capacity) * capacity;
    let items = std::iter::once("Todas las pistas")
        .chain(state.groups.iter().map(|(_, name)| name.as_str()))
        .skip(offset)
        .take(capacity)
        .map(|name| ListItem::new(safe_text(name)))
        .collect::<Vec<_>>();
    let block = panel(
        palette,
        format!(" {} ", state.browse.label()),
        state.group_focused,
    );
    let inner = block.inner(area);
    let list = List::new(items)
        .block(block)
        .highlight_symbol("› ")
        .highlight_style(palette.selection());
    let mut list_state = ListState::default().with_selected(Some(state.group - offset));
    frame.render_stateful_widget(list, area, &mut list_state);
    hits.list(
        inner,
        ListId::Groups,
        offset + list_state.offset(),
        state.groups.len() + 1,
    );
}

fn draw_tracks(frame: &mut Frame<'_>, area: Rect, state: &State, hits: &mut HitMap) {
    let palette = state.palette();
    let frame_block = panel(
        palette,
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
                track_row(
                    palette,
                    &track.title,
                    &track.artists,
                    Some(u64::from(track.duration_secs)),
                )
            })
            .collect::<Vec<_>>();
        let inner = frame_block.inner(area);
        let list = List::new(items)
            .block(frame_block)
            .highlight_symbol("› ")
            .highlight_style(if state.group_focused {
                Style::default()
            } else {
                track_selection(palette)
            });
        let mut list_state = ListState::default().with_selected(Some(selected - start));
        frame.render_stateful_widget(list, area, &mut list_state);
        hits.list(
            inner,
            ListId::Tracks,
            start + list_state.offset(),
            state.visible.len(),
        );
    }
}

fn draw_preview(frame: &mut Frame<'_>, area: Rect, state: &State) {
    let palette = state.palette();
    let lines = state.selected_track().map_or_else(
        || vec![Line::from("Sin pista seleccionada")],
        |track| {
            vec![
                Line::styled(
                    safe_text(&track.title),
                    Style::default()
                        .fg(palette.accent)
                        .add_modifier(Modifier::BOLD),
                ),
                Line::from(""),
                Line::from(vec![
                    Span::raw("Artista: "),
                    Span::styled(
                        safe_text(&track.artists.join(", ")),
                        Style::default().fg(palette.accent),
                    ),
                ]),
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
                Line::from(vec![
                    Span::raw("Duración: "),
                    Span::styled(
                        clock(u64::from(track.duration_secs)),
                        Style::default().fg(palette.success),
                    ),
                ]),
            ]
        },
    );
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: true }).block(panel(
            palette,
            " Vista previa ".into(),
            false,
        )),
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
    fn recommendation_buttons_use_plain_text_labels() {
        let mut state = State::default();
        state.update_recommendations(Ok(vec![InnertubeTrack {
            video_id: "wU26xVT_vBU".into(),
            title: "One More Time".into(),
            artists: vec![],
            artist_refs: vec![],
            album: None,
            album_id: None,
            duration_secs: None,
            thumbnail: None,
            url: "https://music.youtube.com/watch?v=wU26xVT_vBU".into(),
        }]));
        let mut terminal = Terminal::new(TestBackend::new(160, 1)).unwrap();
        terminal
            .draw(|frame| {
                let area = frame.area();
                draw_actions(frame, area, &state, &mut HitMap::new(area));
            })
            .unwrap();
        let row: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert_eq!(
            row.trim(),
            "Reproducir   Añadir   Perfil artista   Descargar   Continuar   Modo: Lista   Azar: no   Cola (0)   Temas   Anterior   Siguiente   Detener   Ayuda"
        );
    }

    #[test]
    fn playback_bar_shows_app_volume() {
        let mut state = State::default();
        state.playback.volume = 75;
        let line = playback_line(&state.playback, None, state.palette(), state.language);
        let text = line
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect::<String>();
        assert_eq!(text, " Detenido · Vol 75% · Lista");

        state.playback.volume = 0;
        let muted = playback_line(&state.playback, None, state.palette(), state.language);
        let muted_text = muted
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect::<String>();
        assert_eq!(muted_text, " Detenido · Vol 0% (silenciado) · Lista");
    }

    #[test]
    fn preview_is_adaptive() {
        for (width, preview) in [(100, true), (70, false), (42, false)] {
            let mut terminal = Terminal::new(TestBackend::new(width, 20)).unwrap();
            terminal
                .draw(|frame| {
                    draw(frame, &State::default(), None);
                })
                .unwrap();
            let buffer = terminal.backend().buffer();
            let drawn: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
            let header_cells = usize::from(width) * if width <= 67 { 2 } else { 1 };
            let tabs: String = buffer.content()[..header_cells]
                .iter()
                .map(|cell| cell.symbol())
                .collect();
            assert_eq!(
                tabs.split_whitespace().collect::<Vec<_>>(),
                [
                    "S.",
                    "Buscar",
                    "1.",
                    "Recomendadas",
                    "2.",
                    "Descargas",
                    "3.",
                    "Temas",
                    "4.",
                    "Ajustes"
                ]
            );
            assert_eq!(drawn.contains("Vista previa"), preview);
        }
    }

    #[test]
    fn search_is_visible_over_another_tab_on_a_small_terminal() {
        let mut terminal = Terminal::new(TestBackend::new(42, 16)).unwrap();
        let state = State {
            queue_open: true,
            search: Some(Search::Editing("Daft Punk".into())),
            ..State::default()
        };
        terminal
            .draw(|frame| {
                draw(frame, &state, None);
            })
            .unwrap();
        let drawn: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(drawn.contains("Buscar"));
        assert!(!drawn.contains("YouTube Music"));
        assert!(drawn.contains("Daft Punk"));
        assert!(!drawn.contains("Cola de esta sesión"));
    }

    #[test]
    fn downloads_have_a_delete_button_but_no_file_size() {
        use super::super::mouse::{Mouse, Response};
        use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
        use nixomusic_catalog::downloads::DownloadIndex;

        let dir = tempfile::tempdir().unwrap();
        let index = DownloadIndex::open(dir.path()).unwrap();
        let mut item = index
            .enqueue("demo.mp3", "https://example.org/demo.mp3")
            .unwrap();
        item.bytes = 987654;
        item.total = Some(1234567);
        let mut state = State {
            downloads_open: true,
            downloads: vec![item],
            ..State::default()
        };
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        let mut mouse = Mouse::default();
        terminal
            .draw(|frame| mouse.hits = draw(frame, &state, None))
            .unwrap();
        let drawn: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(drawn.contains("demo.mp3") && drawn.contains("Eliminar"));
        assert!(!drawn.contains("987654") && !drawn.contains("1234567"));
        assert!(matches!(
            mouse.handle(
                &mut state,
                MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: 3,
                    row: 20,
                    modifiers: KeyModifiers::NONE,
                }
            ),
            Response::Key(KeyCode::Delete)
        ));
    }

    #[test]
    fn theme_preview_changes_the_palette_without_changing_the_saved_theme() {
        let mut terminal = Terminal::new(TestBackend::new(64, 16)).unwrap();
        let state = State {
            theme: Theme::CatppuccinMocha,
            overlay: Some(Overlay::Themes(Theme::TokyoNight.index())),
            ..State::default()
        };
        terminal
            .draw(|frame| {
                draw(frame, &state, None);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let drawn: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
        assert!(drawn.contains("Catppuccin Mocha · guardado"));
        assert!(drawn.contains("Vista previa: Tokyo Night"));
        assert!(
            buffer
                .content()
                .iter()
                .any(|cell| cell.bg == Theme::TokyoNight.palette().background)
        );
    }

    #[test]
    fn cover_preview_is_resized_in_place_with_mouse_clicks_wheel_and_drag() {
        use super::super::mouse::{Mouse, Response};
        use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

        let url = "https://i.ytimg.com/vi/wU26xVT_vBU/default.jpg".to_owned();
        let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
        let mut state = State {
            search: Some(Search::Complete {
                query: "Daft Punk".into(),
                result: Ok(vec![InnertubeTrack {
                    video_id: "wU26xVT_vBU".into(),
                    title: "One More Time".into(),
                    artists: vec![],
                    artist_refs: vec![],
                    album: None,
                    album_id: None,
                    duration_secs: None,
                    thumbnail: Some(url.clone()),
                    url: "https://music.youtube.com/watch?v=wU26xVT_vBU".into(),
                }]),
                selected: 0,
                loading: false,
            }),
            covers: [(
                url,
                Some(Cover {
                    cells: vec![[1, 2, 3]; COVER_SIDE * COVER_SIDE],
                    png: Some(Arc::from([42u8])),
                }),
            )]
            .into(),
            ..State::default()
        };
        let mut mouse = Mouse::default();
        let click = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 88,
            row: 4,
            modifiers: KeyModifiers::NONE,
        };
        let ink = |terminal: &Terminal<TestBackend>| {
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .filter(|cell| cell.symbol() == "▀" && cell.fg == Color::Rgb(1, 2, 3))
                .count()
        };
        terminal
            .draw(|frame| mouse.hits = draw(frame, &state, None))
            .unwrap();
        let preview = ink(&terminal);
        assert!(preview > 0);
        assert!(matches!(
            mouse.handle(&mut state, click),
            Response::Selected
        ));
        terminal
            .draw(|frame| mouse.hits = draw(frame, &state, None))
            .unwrap();
        let enlarged = ink(&terminal);
        assert!(enlarged > preview);
        let drawn: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(drawn.contains("One More Time") && drawn.contains("S. Buscar"));
        assert!(matches!(
            mouse.handle(&mut state, click),
            Response::Selected
        ));
        terminal
            .draw(|frame| mouse.hits = draw(frame, &state, None))
            .unwrap();
        assert_eq!(ink(&terminal), preview);

        let buffer = terminal.backend().buffer();
        let grip = buffer
            .content()
            .iter()
            .position(|cell| cell.symbol() == "↔")
            .unwrap() as u16;
        let drag_start = MouseEvent {
            column: grip % 90,
            row: grip / 90,
            ..click
        };
        assert!(matches!(
            mouse.handle(&mut state, drag_start),
            Response::Selected
        ));
        assert!(matches!(
            mouse.handle(
                &mut state,
                MouseEvent {
                    kind: MouseEventKind::Drag(MouseButton::Left),
                    column: drag_start.column - 8,
                    ..drag_start
                }
            ),
            Response::Selected
        ));
        mouse.handle(
            &mut state,
            MouseEvent {
                kind: MouseEventKind::Up(MouseButton::Left),
                ..drag_start
            },
        );
        terminal
            .draw(|frame| mouse.hits = draw(frame, &state, None))
            .unwrap();
        let dragged = ink(&terminal);
        assert!(dragged > preview && dragged < enlarged);
        assert!(matches!(
            mouse.handle(
                &mut state,
                MouseEvent {
                    kind: MouseEventKind::ScrollDown,
                    ..click
                }
            ),
            Response::Selected
        ));
        terminal
            .draw(|frame| mouse.hits = draw(frame, &state, None))
            .unwrap();
        assert!(ink(&terminal) < dragged);
        assert!(state.overlay.is_none());

        state.native_covers = true;
        terminal
            .draw(|frame| mouse.hits = draw(frame, &state, None))
            .unwrap();
        assert_eq!(ink(&terminal), 0);
        assert!(mouse.hits.inline_cover.is_some());
    }

    #[test]
    fn cover_top_padding_centers_content_and_keeps_odd_extra_at_bottom() {
        assert_eq!(cover_top_pad(20, 12), 4);
        assert_eq!(cover_top_pad(21, 12), 4);
        assert_eq!(cover_top_pad(12, 12), 0);
        assert_eq!(cover_top_pad(8, 12), 0);

        let padded = with_top_padding(2, vec![Line::from("arte"), Line::from("texto")]);
        assert_eq!(padded.len(), 4);
        assert!(padded[0].spans.is_empty() && padded[1].spans.is_empty());
        assert_eq!(padded[2].spans[0].content.as_ref(), "arte");
        assert_eq!(padded[3].spans[0].content.as_ref(), "texto");
    }

    fn centered_cover_track(album: Option<&str>) -> InnertubeTrack {
        InnertubeTrack {
            video_id: "wU26xVT_vBU".into(),
            title: "One More Time".into(),
            artists: vec![],
            artist_refs: vec![],
            album: album.map(str::to_owned),
            album_id: None,
            duration_secs: None,
            thumbnail: Some("https://i.ytimg.com/vi/wU26xVT_vBU/default.jpg".into()),
            url: "https://music.youtube.com/watch?v=wU26xVT_vBU".into(),
        }
    }

    fn centered_cover_state(track: &InnertubeTrack) -> State {
        let url = track.thumbnail.clone().unwrap();
        State {
            covers: [(
                url,
                Some(Cover {
                    cells: vec![[1, 2, 3]; COVER_SIDE * COVER_SIDE],
                    png: Some(Arc::from([42u8])),
                }),
            )]
            .into(),
            ..State::default()
        }
    }

    /// Primera y última fila del búfer que contienen arte de portada (`▀`).
    fn cover_art_span(terminal: &Terminal<TestBackend>, width: u16) -> Option<(u16, u16)> {
        let buffer = terminal.backend().buffer();
        let width = usize::from(width);
        let height = buffer.content.len() / width;
        let mut first = None;
        let mut last = None;
        for y in 0..height {
            let row_has_art = (0..width).any(|x| buffer.content[y * width + x].symbol() == "▀");
            if row_has_art {
                first.get_or_insert(y as u16);
                last = Some(y as u16);
            }
        }
        first.zip(last)
    }

    #[test]
    fn search_cover_is_vertically_centered_with_its_caption() {
        // A 100x30 el cuerpo mide 24 filas y el panel con borde deja 22 útiles.
        let inner_top = 2u16;
        let inner_height = 22u16;
        let cases: [(Option<&str>, u16); 2] = [(None, 0), (Some("Discovery"), 1)];
        for (album, caption_rows) in cases {
            let track = centered_cover_track(album);
            let mut state = centered_cover_state(&track);
            state.search = Some(Search::Complete {
                query: "Daft Punk".into(),
                result: Ok(vec![track]),
                selected: 0,
                loading: false,
            });
            let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
            let mut hits = HitMap::default();
            terminal
                .draw(|frame| hits = draw(frame, &state, None))
                .unwrap();

            let (first, last) = cover_art_span(&terminal, 100).expect("la portada renderiza arte");
            let art_rows = last - first + 1;
            let pad = cover_top_pad(inner_height, art_rows + caption_rows);
            assert_eq!(first, inner_top + pad, "album={album:?}");
            let top_gap = first - inner_top;
            let bottom_gap = inner_top + inner_height - (last + 1 + caption_rows);
            assert!(
                top_gap.abs_diff(bottom_gap) <= 1,
                "la portada no quedó centrada: arriba {top_gap}, abajo {bottom_gap}"
            );

            // La imagen nativa se coloca exactamente sobre los renglones reservados.
            state.native_covers = true;
            terminal
                .draw(|frame| hits = draw(frame, &state, None))
                .unwrap();
            let inline = hits.inline_cover.expect("imagen nativa de portada");
            assert_eq!(inline.area.y, inner_top + pad);
            assert_eq!(inline.area.height, art_rows);
        }
    }

    #[test]
    fn info_panel_cover_is_vertically_centered_in_left_column() {
        let track = centered_cover_track(None);
        let mut state = centered_cover_state(&track);
        state.info_panel = Some(super::super::state::InfoPanel::from_track(
            &track,
            state.language,
        ));
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        let mut hits = HitMap::default();
        terminal
            .draw(|frame| hits = draw(frame, &state, None))
            .unwrap();

        let (first, last) = cover_art_span(&terminal, 100).expect("portada del detalle");
        // Columna izquierda de 34: side 32 -> 16 filas de arte en 22 útiles.
        assert_eq!((first, last), (5, 20));
        assert_eq!(first - 2, 3);
        assert_eq!(24 - (last + 1), 3);

        state.native_covers = true;
        terminal
            .draw(|frame| hits = draw(frame, &state, None))
            .unwrap();
        let inline = hits.inline_cover.expect("imagen nativa del detalle");
        assert_eq!((inline.area.y, inline.area.height), (5, 16));
    }

    #[test]
    fn the_mouse_can_open_search_and_scroll_a_hundred_results() {
        use super::super::mouse::{Mouse, Response};
        use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        let mut mouse = Mouse::default();
        let mut state = State::default();
        terminal
            .draw(|frame| mouse.hits = draw(frame, &state, None))
            .unwrap();
        let event = |kind, column, row| MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        };
        assert!(matches!(
            mouse.handle(
                &mut state,
                event(MouseEventKind::Down(MouseButton::Left), 2, 0)
            ),
            Response::Key(KeyCode::Char('s'))
        ));
        state.search = Some(Search::Complete {
            query: "Prueba".into(),
            result: Ok((0..100)
                .map(|i| InnertubeTrack {
                    video_id: i.to_string(),
                    title: format!("Pista {i}"),
                    artists: vec!["Único".into()],
                    artist_refs: vec![],
                    album: None,
                    album_id: None,
                    duration_secs: Some(179),
                    thumbnail: None,
                    url: String::new(),
                })
                .collect()),
            selected: 91,
            loading: false,
        });
        terminal
            .draw(|frame| mouse.hits = draw(frame, &state, None))
            .unwrap();
        let selected_row = terminal
            .backend()
            .buffer()
            .content()
            .chunks_exact(80)
            .enumerate()
            .find_map(|(index, row)| {
                let drawn: String = row.iter().map(|cell| cell.symbol()).collect();
                drawn.contains("›").then_some((index, row))
            })
            .unwrap();
        let palette = state.palette();
        assert!(
            selected_row
                .1
                .iter()
                .any(|cell| cell.symbol() == "Ú" && cell.fg == palette.accent)
        );
        assert!(
            selected_row
                .1
                .iter()
                .any(|cell| cell.symbol() == "9" && cell.fg == palette.success)
        );
        assert!(matches!(
            mouse.handle(
                &mut state,
                event(MouseEventKind::ScrollDown, 5, selected_row.0 as u16)
            ),
            Response::Selected
        ));
        assert_eq!(state.search.as_ref().unwrap().index(), 94);
        terminal
            .draw(|frame| mouse.hits = draw(frame, &state, None))
            .unwrap();
        let click = event(MouseEventKind::Down(MouseButton::Left), 5, 2);
        assert!(matches!(
            mouse.handle(&mut state, click),
            Response::Selected
        ));
        assert!(matches!(
            mouse.handle(&mut state, click),
            Response::Key(KeyCode::Enter)
        ));
    }
}
