# MEMORY — ¿En qué punto va el proyecto ahora mismo?
<!-- Mantén aquí el contexto vivo que una IA necesita conocer para continuar el trabajo correctamente. -->

## Estado actual
<!-- Describe brevemente en qué estado se encuentra actualmente el proyecto. -->
Fases 0 a 3 terminadas. El reproductor funciona completo, con MPRIS e icono en la bandeja.

## Trabajo realizado recientemente
<!-- Resume los cambios o avances importantes realizados recientemente. -->
Fase 3: MPRIS, icono en la bandeja con "Salir", y la música sigue al cerrar la ventana. Se corrigió que las imágenes PNG con transparencia no abrían.

Mapa del código:
- `src/main.rs`: arranque y cierre.
- `src/bus.rs`: hilo D-Bus con MPRIS. Recibe `Status` y manda `Action` a `player::dispatch`.
- `src/tray.rs`: icono de la bandeja y su menú, en la misma conexión D-Bus.
- `src/player.rs`: controlador, único dueño del estado. La interfaz y MPRIS solo muestran lo que él dice. Tras cambiar algo hay que llamar a `announce`.
- `src/audio.rs`: hilo de audio, voces y fundidos.
- `src/order.rs`: qué canción sigue (lista, aleatorio, cola, anterior).
- `src/library.rs`: SQLite, lectura de carpetas y etiquetas, orden y búsqueda.
- `src/cover.rs`: portadas y fondo, decodificados fuera de la interfaz.
- `src/config.rs`: configuración TOML y rutas.
- `src/settings.rs`: ventana de ajustes.
- `ui/player.slint`: propiedades y eventos que unen la interfaz con Rust.

## Trabajo actual
<!-- Explica qué se está haciendo en este momento y qué contexto necesita la IA para continuarlo. -->
Nada a medias.

## Problemas conocidos
<!-- Registra problemas, errores, limitaciones o situaciones pendientes que la IA debe conocer. -->
- Jugoo tiene Strawberry fijo como reproductor de su modo "Reproductor" (`shell/servicios/multimedia/media.py`). Rustica aparece ahí como un reproductor MPRIS más.
- No hay acceso en el menú de aplicaciones (archivo .desktop).
- El fondo admite PNG y JPG, no WebP.
- Solo se usan portadas incrustadas en el archivo, no imágenes sueltas de la carpeta.
- La cola no se puede ver ni deshacer; solo se muestra la siguiente canción.

## Contexto importante
<!-- Guarda información relevante que no encaje mejor en PRD, Architecture, Rules, Tasks o Decisions. -->
- Equipo principal: Celeron N4020, 2 núcleos, 1366x768, Hyprland con configuración en Lua.
- `cargo build` tarda segundos; `cargo build --release` tarda varios minutos. Usar el segundo solo al cerrar una fase.
- `cargo test` cubre audio, orden, biblioteca, configuración y portadas.
- Datos del usuario: `~/.config/rustica/config.toml`, `~/.local/share/rustica/library.db`, `~/.cache/rustica/covers`.
- "Seguido" sigue el orden elegido (nombre, artista o fecha), aunque la búsqueda reordene lo que se ve. El aleatorio nunca cambia la lista visible.
- Para probar sin que suene, `PIPEWIRE_ALSA='{ target.object = NOMBRE }'` lleva el audio a una salida virtual. `PULSE_SINK` no sirve.

## Próximo paso
<!-- Indica cuál es el siguiente paso lógico para continuar el trabajo. No tiene que ser una tarea rígida. -->
Sin fase definida. Pendientes posibles en "Problemas conocidos".

#notas
<!-- Notas libres que puedan resultar útiles durante el desarrollo y que todavía no necesiten una sección propia. -->
