# DECISIONS — ¿Por qué elegimos esto y no otra cosa?
<!-- Registra decisiones importantes del proyecto cuyo motivo pueda ser necesario recordar posteriormente. -->

## Decisiones técnicas
<!-- Agrupa aquí decisiones relacionadas con tecnologías, arquitectura, herramientas o implementación. -->

### ADR-001 — Rust con rustup en el home

**Fecha:** 2026-12-22

**Decisión:** instalar Rust estable con rustup, perfil minimal más clippy y rustfmt.

**Motivo:** elegido por el usuario. No necesita sudo y funciona igual en cualquier distribución.

**Alternativas consideradas:** paquete `rust` de pacman (necesita sudo y solo sirve en Arch).

**Consecuencias:** se actualiza con `rustup update`, no con el sistema. Slint 1.19 exige Rust 1.95 o superior.

### ADR-002 — Dependencias con las funciones mínimas

**Fecha:** 2026-12-22

**Decisión:** desactivar las funciones por defecto de las bibliotecas grandes y activar solo las que se usan.
- Slint: solo Wayland. Sin X11, Qt, accesibilidad por D-Bus ni bandeja del sistema.
- Rodio: solo reproducción y Symphonia para MP3, FLAC, OGG, WAV y AAC/M4A.
- rusqlite: usa el SQLite del sistema en vez de compilar una copia.
- zbus: sobre Tokio, para no llevar dos runtimes.

**Motivo:** binario más pequeño, arranque más rápido y menos compilación en un Celeron.

**Alternativas consideradas:** funciones por defecto de cada biblioteca.

**Consecuencias:** Symphonia no aparece en Cargo.toml porque entra a través de Rodio. En un escritorio X11 la app no abre; se arregla añadiendo `backend-winit-x11`.

### ADR-003 — Liberation Sans en lugar de Arial

**Fecha:** 2026-12-23

**Decisión:** la interfaz pide "Liberation Sans" (`Theme.font` en `ui/theme.slint`).

**Motivo:** Arial es propietaria y no viene en Linux. Slint busca la fuente por nombre exacto y no aplica los alias de fontconfig, así que pedir "Arial" acababa en Noto Sans.

**Alternativas consideradas:** instalar `ttf-ms-fonts` (AUR), incrustar una fuente en el binario.

**Consecuencias:** Liberation Sans tiene las mismas medidas que Arial. Si se instala Arial, se cambia en una línea.

### ADR-004 — Dibujar la interfaz por software, sin OpenGL

**Fecha:** 2026-12-23

**Decisión:** usar solo el renderizador por software de Slint.

**Motivo:** medido en el Celeron N4020, dos veces cada uno y con otra compilación en marcha:
- Software: la ventana abre en 0,33 s y 0,67 s, con 51 MB de RAM.
- OpenGL (femtovg): abre en 1,26 s y 1,16 s, con 121 MB de RAM.
- En reposo los dos gastan 0 % de CPU.

**Alternativas consideradas:** femtovg (OpenGL).

**Consecuencias:** las animaciones las paga la CPU, así que conviene que muevan zonas pequeñas de la ventana.

### ADR-005 — Dos perfiles de compilación

**Fecha:** 2026-12-23

**Decisión:** `cargo build` para el día a día y `cargo build --release` solo para la versión que se usa.

**Motivo:** la versión final usa LTO y en este equipo tarda varios minutos en cada cambio. El perfil de desarrollo reutiliza las bibliotecas ya optimizadas.

**Alternativas consideradas:** usar siempre `--release`; quitar LTO.

**Consecuencias:** la carpeta `target` ocupa más porque guarda los dos perfiles.

### ADR-006 — Cada salto es una voz nueva con su propio volumen

**Fecha:** 2026-12-23

**Decisión:** reproducir, saltar, reanudar y cambiar de canción abren una "voz" nueva y apagan la anterior. El volumen sube o baja muestra a muestra dentro del audio.

**Motivo:** un solo mecanismo cubre el cruce entre canciones, la pausa suave y los saltos sin chasquidos.

**Alternativas consideradas:** el reproductor de Rodio cambiando el volumen con un temporizador (más despertares de CPU y escalones audibles).

**Consecuencias:** tiempos en `src/player.rs`: cruce automático 4 s, cambio manual 0,9 s, pausa 0,35 s. En canciones cortas el cruce dura como mucho un cuarto de la canción. A los 10 s en pausa se cierra la salida de audio para no gastar CPU.

### ADR-007 — Dos capas fijas en lugar de reconstruir el panel

**Fecha:** 2026-12-23

**Decisión:** el panel izquierdo y la barra de progreso tienen dos capas (A y B) que se alternan en cada canción.

**Motivo:** nada se reconstruye al cambiar de canción y la entrante y la saliente se pueden ver a la vez durante el cruce.

**Alternativas consideradas:** crear los elementos de nuevo en cada cambio.

**Consecuencias:** quien cambie la canción escribe en la capa oculta y luego invierte `deck-b`.

### ADR-008 — Explorador de carpetas propio

**Fecha:** 2026-12-23

**Decisión:** las carpetas se eligen dentro de la ventana de ajustes.

**Motivo:** abre al instante, mantiene la coherencia visual y no arranca el diálogo de GTK.

**Alternativas consideradas:** diálogo del sistema por xdg-desktop-portal.

**Consecuencias:** no muestra carpetas ocultas. Solo lee la carpeta que se está viendo.

### ADR-009 — Qué se guarda y dónde

**Fecha:** 2026-12-23

**Decisión:** TOML para carpetas, fondo, volumen, modo, repeticiones y orden. SQLite para canciones, canción actual, segundo y cola.

**Motivo:** al abrir se muestra la biblioteca guardada y después se revisan las carpetas en segundo plano, leyendo solo los archivos nuevos o modificados.

**Alternativas consideradas:** releer todas las carpetas en cada inicio.

**Consecuencias:** el segundo se guarda cada 10 s, al pausar, al cambiar y al cerrar. Si una carpeta no está disponible (disco desconectado), sus canciones se conservan.

### ADR-010 — MPRIS y bandeja en una sola conexión, solo con zbus

**Fecha:** 2026-12-23

**Decisión:** implementar MPRIS, el icono de la bandeja y su menú directamente con zbus, en un hilo propio.

**Motivo:** no añade bibliotecas. El hilo duerme hasta que algo cambia y entonces emite una sola señal con lo que cambió, así Jugoo no tiene que estar preguntando.

**Alternativas consideradas:** la bandeja incluida en Slint (trae la biblioteca ksni y otro runtime asíncrono), la biblioteca mpris-server.

**Consecuencias:** la posición no se anuncia de forma continua, como manda MPRIS: se lee cuando se pide y se avisa con `Seeked` en los saltos. El porcentaje es `Position / mpris:length`. `LoopStatus` es `Track` con repetición infinita y `None` en los demás casos.

### ADR-011 — Una sola copia, viva en segundo plano

**Fecha:** 2026-12-23

**Decisión:** cerrar la ventana la oculta. Se sale con "Salir" en la bandeja o con `Quit` de MPRIS. Abrir Rustica otra vez muestra la copia que ya está en marcha.

**Motivo:** MPRIS debe seguir disponible sin ventana, y dos copias sonarían a la vez.

**Alternativas consideradas:** cerrar el programa con la ventana.

**Consecuencias:** si no hay D-Bus, cerrar la ventana sí cierra el programa, para no dejarlo sin forma de salir.
