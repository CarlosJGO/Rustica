# ARCHITECTURE — ¿Cómo va a funcionar por dentro?

## Stack tecnológico

### Lenguajes
- Rust: para toda la aplicación, tanto lógica interna como integración con el sistema.

### Interfaz
- Slint: framework para desarrollar una interfaz gráfica nativa, ligera y declarativa.
- slint-rs: integración de Slint con Rust.

### Motor de audio
- Rodio: reproducción y control del audio.
- Symphonia: decodificación de formatos de audio como MP3, FLAC, OGG, WAV y AAC.

### Metadatos y biblioteca musical
- Lofty: lectura y extracción de metadatos de archivos musicales, incluyendo etiquetas y portadas.
- SQLite: almacenamiento local de la biblioteca, metadatos indexados y configuración relacionada.
- rusqlite: integración de SQLite con Rust.

### Comunicación con Linux
- D-Bus: sistema de comunicación entre procesos utilizado por el escritorio Linux.
- MPRIS: estándar para exponer los controles y la información del reproductor a otras aplicaciones.
- zbus: biblioteca Rust para implementar la comunicación D-Bus y MPRIS.

### Concurrencia y coordinación
- Tokio: runtime asíncrono para las tareas que lo requieran, como la comunicación D-Bus y las operaciones de fondo.
- Canales de comunicación de Rust: coordinación entre el motor de reproducción, la biblioteca y la interfaz gráfica.

### Configuración y almacenamiento
- Serde: serialización y deserialización de datos.
- TOML: formato para almacenar configuraciones, como las carpetas musicales y preferencias del usuario.

### Herramientas de desarrollo
- Cargo: gestión de dependencias, compilación y ejecución del proyecto.
- Clippy: análisis estático y detección de posibles errores y malas prácticas en Rust.
- rustfmt: formato consistente del código.
- Git: control de versiones.

---- 

## Componentes
El programa estará dividido en varias partes, cada una con una responsabilidad específica.

### Interfaz gráfica
Se encarga de mostrar la biblioteca musical, las canciones, las portadas y los controles de reproducción. También permite configurar las carpetas que se utilizarán para buscar música.

### Motor de reproducción
Es el encargado de reproducir las canciones y controlar el audio. Maneja la reproducción, pausa, cambio de canciones, volumen, posición y modo aleatorio.

### Biblioteca musical
Se encarga de recorrer únicamente las carpetas seleccionadas por el usuario, encontrar canciones y obtener sus metadatos. También permite buscar y organizar las canciones.

### Sistema MPRIS
Permite que otras aplicaciones y componentes del escritorio se comuniquen con el reproductor. Expone información de la canción actual, su progreso y los controles de reproducción.

### Gestión de datos
Se encarga de guardar y consultar la información de la biblioteca, las configuraciones y las portadas almacenadas.

--- 

## Flujo de datos

1. El usuario configura las carpetas desde la interfaz.
2. La biblioteca musical recorre esas carpetas y encuentra los archivos compatibles.
3. Lofty extrae la información de las canciones y SQLite guarda los resultados.
4. La interfaz consulta la biblioteca y muestra las canciones disponibles.
5. Cuando el usuario selecciona una canción, el motor de audio se encarga de reproducirla.
6. El motor mantiene actualizado el estado de reproducción y la posición de la canción.
7. MPRIS expone esa información y recibe comandos de otras aplicaciones.
8. La interfaz y MPRIS utilizan el mismo estado del reproductor para evitar diferencias entre lo que se muestra y lo que realmente está sonando.

--- 

## Integraciones
### Linux
El reproductor estará diseñado inicialmente para Linux y utilizará las capacidades del sistema para reproducir audio y comunicarse con otras aplicaciones.
### MPRIS / D-Bus
Será la principal integración externa del proyecto. Permitirá controlar el reproductor desde Jugoo, Hyprland, Playerctl y otras aplicaciones compatibles.
Permitirá:
- Reproducir y pausar.
- Pasar a la siguiente canción y volver a la anterior.
- Consultar la canción actual.
- Consultar la duración y posición de reproducción.
- Obtener información de la portada.
- Cambiar la posición de reproducción cuando sea compatible.
No se implementará una API HTTP propia inicialmente.

### Sistema de archivos
El reproductor accederá únicamente a las carpetas musicales seleccionadas por el usuario. No realizará búsquedas automáticas en otras ubicaciones del equipo.

--- 

## Persistencia de datos
La información se guardará localmente, sin necesidad de servidores ni servicios externos.
Se utilizarán los siguientes elementos:
- SQLite: guardará la información de las canciones encontradas, sus metadatos y las rutas de los archivos.
- TOML: guardará las configuraciones del usuario, principalmente las carpetas musicales seleccionadas y otras preferencias.
- Caché de portadas: almacenará las imágenes de los álbumes para evitar tener que extraerlas constantemente de los archivos originales.
Los archivos musicales originales no se copiarán ni modificarán. El reproductor trabajará directamente con ellos desde sus ubicaciones originales.

---

## Ejecución y despliegue
El programa se compilará como una aplicación nativa de Linux utilizando Cargo.
Se podrá iniciar desde el menú de aplicaciones o desde una terminal.
El reproductor deberá poder permanecer funcionando en segundo plano sin necesidad de mantener su ventana abierta, permitiendo que MPRIS siga disponible para otras aplicaciones.
Al cerrar completamente el programa, los datos de la biblioteca y las configuraciones permanecerán guardados.

## Reproducibilidad
Para preparar el entorno de desarrollo será necesario:
- Tener instalado Rust y Cargo.
- Tener instaladas las dependencias del sistema necesarias para compilar Slint y reproducir audio en Linux.
- Obtener el código fuente del proyecto.
- Ejecutar `cargo build` para compilar la aplicación.
- Utilizar el archivo `Cargo.lock` para mantener las mismas versiones de las dependencias.

El proyecto deberá poder compilarse y ejecutarse en otros equipos Linux que cumplan con los requisitos necesarios, incluyendo equipos de recursos limitados.