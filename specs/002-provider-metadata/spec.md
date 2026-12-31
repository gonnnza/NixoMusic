# Feature Specification: Metadatos online

**Estado**: búsqueda y sugerencia implementadas. MusicBrainz verificado contra
su API pública; falta validar YouTube con una clave real.

## Historias y aceptación

- **P1 — Consultar MusicBrainz.** `metadata search musicbrainz QUERY` lista
  grabaciones con créditos, posibles álbumes y duración cuando esté disponible.
  Verificación: una respuesta de muestra se convierte sin inventar campos.
- **P1 — Consultar YouTube.** `metadata search youtube QUERY` consulta la API
  oficial de videos. Requiere una clave en `NIXOMUSIC_YOUTUBE_API_KEY`; sin clave
  devuelve error `5` sin abrir la base de datos ni enviar solicitudes.
- **P2 — Revisar una coincidencia.** `metadata match PROVIDER ID_O_RUTA`
  compara candidatos con la pista local. Solo sugiere un candidato si es único
  y coinciden título, créditos y duración (±3 s), y álbum si existe en el
  archivo. El canal de un video no cuenta como crédito de artista.

## Requisitos

- Los comandos locales y la TUI no consultan la red por sí solos.
- Los resultados son informativos; no se escriben tags ni campos del catálogo
  con datos remotos. La API de YouTube aquí no se usa para obtener audio.
- Consultas HTTPS con tiempo de espera y límite de respuesta. No se siguen
  redirecciones ni se exponen claves, URLs con datos de consulta o cuerpos del
  proveedor en errores. Ante rechazo o cuota agotada, el catálogo sigue local.
- En `match` solo se envía el título de la pista; el resto de la comparación
  ocurre localmente.
