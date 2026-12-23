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
