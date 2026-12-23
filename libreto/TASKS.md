# TASKS — ¿Qué hay que construir y en qué orden?
<!-- Organiza aquí el trabajo real del proyecto. Las fases y tareas dependen del proyecto; esta estructura no es obligatoria. -->

# Fase 0 - dependencias
- [x] instalar en el proyecto o pc todas las dependencias que se necesiten para empezar a trabajar.
- [x] crear el archivo de dependencias del proyecto y hacer un archivo que las intale todas en el proyecto o pc que no las tenga.

## Fase 1 — Frontend
<!-- Define una etapa de trabajo y cambia su estado cuando corresponda: Pendiente, En progreso o Hecho. -->
- [x] crear el panel derecho,  el panel izquierdo y un panel inferior (el derecho e inferior comparten el mismo espacio):
    - [x] en el panel izquierdo debe ir la informacion de la cancion de la cancion:
        - [x] parte superior la portada de la cancion que tome de punta pared izquierda a pared derecha del panel
        - [x] debajo el titulo de la cancion, en negrita y centrada.
        - [x] debajo del titulo el nombre del artista.
        - [x] debajo de ese 2 botones:
            - [x] para cambiar el orden de la musica (aleatorio o seguido)
            - [x] cantidad de repeticiones antes de cambiar la cancion (puede ser un numero del 1 al 3 y mas alla pues nunca cambia la cancion y pues se repite siempre)
            - [x] Ordenar canciones (el otro solo decide el orden de reproduccion, este el como se ve la lista) donde sus ordenes deben ser: Nombre, artista, modificacion del archivo/creacion.
        - [x] denajo de este el icono de sonido y la barra de sonido de la app.
        - [x] debajo de este y pequeño la portada y nombre y artista de la siguiente cancion que se va a reproducir.
    - [x] crear panel derecho:
        - [x] Barra de busqueda
        - [x] lista de canciones.
    - [x] crear panel inferior:
        - [x] barra de progreso de la cancion actual de punta a punta dejando margenes a derecha e izquierda.
        - [x] centrados:
            - [x] boton para pausar y despausar la cancion (que transicione suave entre un icono el otro con el toque)
            - [x] Boton a derecha y boton a izquierda para pasar la cancion a la anterior o a la siguiente.
            - [x] Botones a la izquierda derecha de esos para saltar o retroceder 5 segundos la cancion.
        - [x] engranaje en esquina inferior izquierda para abrir una ventana de ajustes.

# Fase 2 — Backend del frontend
- [x] el boton de engranaje saca una ventana para elegir las carpetas que se deben leer que será de donde salgan las canciones.
- [x] el panel izquierdo debe ser reutilizable con cada cancion y no recontruirse completo con cada cambio.
- [x] la portada debe hacer trancision suave con la portada de la cancion que venga a continuacion, lo mismo para el titulo y en general los datos de la cancion
- [x] la cancion debe hacer la transcicion suave entre canciones y pausa-despausa ya explicada en el libreto/DESIGN.md
- [x] hacer que la barra de progresos marque el progreso con color naranaja y con esto "<>" como el punto por el que va la cancion y que la barra refleje la trancision de la cancion haciendo aparecer otro punto al comienzo y luego ir desvaneciendo el de la cancion que ya estaba.
- [x] la barra de busqueda filtra la lista de canciones y la va organizando de tal forma que no la vacia si no que va colocando por encima las que van coincidiendo pero colocar un pequeño indicador (solo visual) de que "hasta este punto van las coincidencias" (el filtro es basado en nombre y artista y va apilando los coincidentes)
- [x] con click derecho a una cancion sale un mini menú de opciones para decirdir si esta será la cancion a continuacion y que si dando a esa opcion luego doy la misma opcion en otra cancion se vaya formando una cola interna.
- [x] aplicar logica de guardado de referencia de canciones y el progreso de la misma y la que estaba seleccionada, en el sentido en el que no tener que volver a cargar todas las canciones cada que se abre la app y tener un reanudado rapido teniendo la referencia a la cancion que se estaba reproduciendo y el segundo por el que iba la cancion. con las tecnologias de bases de datos.
- [x] agregar logica de cambio de cancion aleatoria (seria interno y no visual, tenerlo en aleatorio no debe cambiar el como se ve la lista) 
- [x] agregarle la logica al boton de repeticiones de canciones

# Fase 3 - MPRIS
- [x] Exponer MPRIS de forma optima sabiendo que jugoo no debe estar pendiente ya que mediante esto se manda una notificacion al sistema por un cambio:
    - [x] pausa
    - [x] despausa
    - [x] Siguiente
    - [x] Anterior
    - [x] Subir volumen
    - [x] bajar volumen
    - [x] porcentaje de progreso de la cancion actual.
    - [x] Portada 
- [x] icono en la bandeja del sistema con la opcion de salir, que cierra el programa por completo.
