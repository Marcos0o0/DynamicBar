# Nunvi

Nunvi, antes DynamicBar: barra nativa para Windows, escrita en Rust y publicada bajo **GPL-3.0-only**. Copyright (C) 2026 [Marcos0o0](https://github.com/Marcos0o0). Puedes usar, modificar y distribuir la app bajo los términos de [GPLv3](LICENSE). Se proporciona sin garantía.

Beta **0.4.29** para Windows x64 con música y letra sincronizada, temporizador/Pomodoro, Guardados, recordatorios, Copias automáticas con opción de desactivar y controles del equipo. El nombre visible y el acceso de Inicio son Nunvi; los nombres internos de instalación, perfil, ejecutable y canal permanecen estables para actualizar sin perder datos. El repositorio conserva su URL anterior. Los ZIP anteriores se conservan; las entregas publicadas se instalan desde el canal privado de actualizaciones.

0.4.29 da más espacio a Inicio: elimina el separador pegado a la ciudad, abrevia la ubicación sin cambiar la zona guardada y añade fecha e iconos de procesador/memoria. El actualizador distingue descarga, verificación, instalación e inicio; muestra la versión instalada al completar y permite reintentar los errores sin quedarse al 100 %.

0.4.28 verifica las descargas mediante SHA-256 de .NET, sin depender de Get-FileHash. La comprobación nativa previa dispone de hasta tres minutos y sigue siendo cancelable. Si falla, conserva la instalación anterior.

0.4.27 corrige el arranque de los auxiliares PowerShell: se emite un único marcador UTF-8 incluso si el script incluido ya lo trae. Evita que el actualizador se cierre antes de mostrar su ventana. La misma normalización protege los auxiliares de controles, archivos y clima.

0.4.26 corrige la doble pintura del deslizador de tamaño: solo se muestra el control personalizado y su pomo coincide con el área de arrastre. El estado aparece debajo, sin contador «5 de 9», y el botón se llama **Tamaño predeterminado**. Conserva los nueve pasos y Guardar/Cancelar.

La beta **0.4.25** del canal privado agrupa:

- **Inicio:** hora, clima, CPU/RAM, volumen general, silencio, micrófono y accesos al mezclador y a la salida de audio. La zona bajo el clima permite cambiarla directamente.
- **Música:** sin reloj/clima duplicados; volumen y silencio del reproductor, con acceso separado al mezclador. Si Windows no identifica la aplicación, el control queda desactivado. En navegadores puede afectar a otras pestañas de la misma app.
- **Respuesta del sonido:** los cambios rápidos conservan la última intención mientras Core Audio confirma, sin repetir el mismo silencio ni devolver temporalmente el deslizador a un valor antiguo. Los cambios de dispositivo descartan destinos anteriores.
- **Notificaciones:** avisos breves con logo o campana dentro de Música, sin cambiar de sección ni pausa de 30 s entre avisos de la misma app. Se mantienen privacidad y concentración.
- **Copias y Notificaciones:** filtros visibles y Ver todo para recuperar resultados sin borrar contenido, cambiar privacidad ni marcar avisos leídos. Los textos informativos vacíos se omiten con Tab y las búsquedas sin cambios conservan la selección.
- **Navegación:** Esc vuelve del mezclador a su origen; otro Esc repliega. Los atajos de canción no actúan dentro del mezclador y el foco vuelve a los controles de la sección. Los controles rápidos muestran iconos y estado.

La guía F1 está actualizada. La prueba manual con reproductores, dispositivos y notificaciones reales sigue pendiente; las comprobaciones automatizadas usan datos sintéticos.

0.4.24 corrige el centrado de la hora y el clima cuando aparece la campana. En los tamaños pequeños se reserva espacio para el indicador sin cambiar el tamaño de letras ni iconos. Conserva las novedades de 0.4.23.


Novedades de la beta 0.4.23: **Inicio** reemplaza a Equipo y reúne reloj, clima y CPU/RAM del sistema. La apertura general elige Música si está reproduciendo e Inicio si está en pausa o no hay sesión; las secciones elegidas manualmente se conservan mientras se usan. El reloj compacto permite abrir Inicio sin cerrar el reproductor. La portada abre Música. Los avisos tienen un pulso finito dentro del contorno, respetando Reducir movimiento y concentración; Guardados se conserva.

Ajustes/Apariencia ofrece nueve tamaños por pasos, una silueta que previsualiza el ancho y las esquinas, y Tamaño predeterminado para restablecer solo esa elección. Guardar aplica y Cancelar conserva el estado anterior. Los tamaños nuevos amplían la barra y los paneles sin agrandar letras ni iconos.

**Notificaciones de otras apps:** recepción automática con permiso de Windows; al abrir la sección se solicita si falta. Se puede desactivar desde Ajustes → Copias y notificaciones. El EXE permite intentar la recepción sin identidad de paquete, como el puente de Electron; si no hay suscripción a eventos utiliza consulta cada tres segundos, solo mientras está activado. Windows puede denegar el acceso o no admitirlo en ese equipo; la recepción real sigue pendiente de prueba manual. La demo no lee notificaciones reales. El historial anterior se ignora y el contenido se muestra por defecto; puede ocultarse desde Ajustes.

Incluye distribución lateral de Música, confirmaciones de copia centradas, metadatos de producto/versión de Windows y elección de consultas a LRCLIB en instalación y Ajustes. La firma digital sigue pendiente. La variante con identidad de paquete es opcional y experimental; su registro sí requiere MSIX firmado de confianza. [Preparación, registro y límites](packaging/NOTIFICATIONS.md).

## Letras

Corrección local **0.4.3**: el reloj en reposo usa anchos S/M/L de 156/176/196 DIPs, con grupo icono/hora centrado, separación de 12 DIPs y campo de hora de 64 DIPs a 22 DIPs en los tres tamaños. El ancho con música y el panel abierto se conservan. Los ZIP 0.4.1 y 0.4.2 mantienen sus bytes originales.

La vista abierta muestra anterior, actual y siguiente; la barra cerrada conserva solo la actual. El realce es tenue, la transición dura 180 ms y se omite con movimiento reducido. Sin letra sincronizada se muestra título y artista.

## Mezclador de aplicaciones

El mezclador se abre dentro de Nunvi desde **Inicio → Mezclador**, desde Música y desde **Ajustes → Controles**.

Permite cambiar volumen general, ajustar y silenciar cada aplicación con sesión de audio en la salida predeterminada de Windows. Las sesiones de una misma aplicación se agrupan: si tienen niveles distintos se muestra el mayor; mover el control iguala esas sesiones y silenciar conserva sus niveles. Los navegadores pueden compartir audio entre pestañas. La lista se desplaza con rueda, barra o teclado.

Los cambios externos se reflejan por eventos de Core Audio; el trabajador y sus suscripciones se cierran al salir del panel. Los controles conservan sus destinos durante el arrastre y descartan órdenes de una salida o sesión sustituida. Queda pendiente la prueba manual con varias aplicaciones y cambios de auriculares/altavoces. No añade dependencias.

## Compilar y comprobar

La 0.4.2 añade dos funciones aprobadas y un aviso de novedades:

- **Inicio con Windows en el instalador.** Activado inicialmente en una primera instalación; se puede desmarcar. Reinstalar conserva la elección y no revierte una desactivación de Windows. Ajustes → Inicio con Windows mantiene el control existente.
- **Adaptación lateral.** Arrastrar con botón derecho junto al borde izquierdo/derecho adapta contorno, barra cerrada y apertura hacia el interior. Retirarla del borde recupera el modo libre; Esc cancela. Ajustes → Posición también ofrece bordes explícitos. Se recuerda por monitor, respetando posiciones antiguas.
- **Novedades automáticas.** Solo en la app instalada y con clave de beta guardada: consulta del anuncio al minuto de iniciar y cada seis horas. Una versión nueva muestra un aviso breve y un indicador en Ajustes. Clic en el aviso o Revisar actualización abre el actualizador. No descarga el ejecutable ni instala automáticamente; la demo y las ejecuciones directas no hacen la consulta periódica. Concentración evita el aviso emergente, conservando el indicador.

Estas rutas tienen pruebas sintéticas y de composición oculta; instalación/inicio de sesión, arrastre entre monitores físicos y consulta al canal con clave real requieren el recorrido manual.

Necesitas Windows x64, Rust con el destino x86_64-pc-windows-msvc y las herramientas C++ de Visual Studio Build Tools/SDK de Windows. El proyecto usa CRT estático mediante .cargo/config.toml.

```powershell
cargo test --locked
cargo build --locked --release
.\target\release\dynamicbar-native-preview.exe --version
.\target\release\dynamicbar-native-preview.exe --demo
```

Para empaquetar después de compilar, powershell -NoProfile -ExecutionPolicy Bypass -File package-release.ps1 -SkipBuild. No publica archivos. El ejecutable admite --install para instalar por usuario y --updates para buscar actualizaciones manualmente. El canal actual es una beta privada y necesita una clave facilitada por el mantenedor. No se incluye ninguna clave en este repositorio.

Lee [privacidad](PRIVACY.md), [desinstalación](UNINSTALL.md) y [Code signing policy](SIGNING.md). Las licencias de dependencias se conservan en THIRD-PARTY-NOTICES.txt.

## Compilaciones y firma

GitHub Actions comprueba el código y genera un artefacto **sin firma** a partir de este repositorio. No publica versiones en el canal privado, solicita firmas ni utiliza claves de beta. La firma gratuita de SignPath aún no está concedida; consulta [Code signing policy](SIGNING.md).

El código de este repositorio corresponde a la versión Rust. La app anterior de Electron y la evidencia local de desarrollo quedan fuera de esta publicación.

Bloque local **0.4.4**: cambio de tamaño compacto con resorte amortiguado; glow tenue también en reposo; letras de tres líneas con actual más grande y transición de 220 ms. El mezclador se abre desde Volumen dentro de Música, con iconos transparentes uniformes. Copias y Notificaciones tienen más espacio sobre la búsqueda; el nombre visible reemplaza Avisos. Los ZIP anteriores y el canal privado se conservan.

0.4.6: normaliza artista/álbum combinado de Apple Music para consultar letras. Solo retira sufijos de álbum verificados o el single/EP del mismo título; conserva las comprobaciones de coincidencia de LRCLIB. Los acentos fijos como Arena mantienen su color; Carátula sigue la portada.

0.4.7: letras de lectura sin caret, espaciado adaptado al texto, desplazamiento de líneas largas cerrada tras 1,5 s, acceso Mezclador, búsquedas centradas y captura automática con control en Ajustes. Reducir movimiento desactiva desplazamiento.

0.4.8: Ajustes → Esquinas permite elegir rectas, suaves (contorno original), redondas o muy redondas, con miniatura de vista previa. Guardar aplica y Cancelar conserva. Silueta, glow, máscara y apertura comparten el mismo contorno también en los laterales.

0.4.9: un archivo temporal descargado bloqueado por Windows o antivirus ya no interrumpe el cierre de la actualización ni deja los botones ocupados. El fallo de limpieza no altera el resultado de la instalación; se reintenta al cerrar el actualizador.

0.4.10: Notificaciones identifica la app por su logo local cuando Windows lo facilita, tanto en el aviso breve como en la lista; fallback de inicial/campana. La campana azul con contador y ayuda al pasar el puntero sustituye al punto sin etiqueta. Iconos cacheados en memoria; no se consulta internet ni se revela contenido privado para identificarlos.

0.4.11: lateral cerrado de 64 px, solo portada y campana; Ajustes en Apariencia, Uso y Sistema. Uso → Ocultar hasta acercar el cursor al borde es opcional, conserva una zona de activación de 4 px y oculta tras 650 ms fuera de la barra cerrada. No oculta durante arrastre, menús, ajustes o controles capturados.

0.4.13: al abrir Actualizaciones busca con la clave guardada, oculta esa clave tras Cambiar clave y ofrece Actualizar y reiniciar sin una segunda confirmación. Ajustes puede cerrarse al reiniciar desde el actualizador; cambios sin guardar se descartan. Primera instalación conserva su confirmación y opciones de privacidad.

Al ocultarse por proximidad conserva una pequeña píldora de 36 × 4 DIP junto al borde, vertical en los laterales. No contiene información, no captura clics ni foco y desaparece al revelar la barra. No se muestra al ocultar por pantalla completa o por un rato.

La 0.4.13 también simplifica Notificaciones: filas con icono, app y título, contenido visible de forma predeterminada y privacidad en Ajustes → Uso. Sin botón Mostrar ni recuento de la sesión. Iconos locales de Windows con fallback a AppsFolder para apps de escritorio.

0.4.14: clima opcional junto al reloj cuando no hay música. Apariencia → Clima permite detectar una zona aproximada por IP, confirmarla o corregirla, cambiarla o desactivarla. Se recuerda la zona confirmada; no se solicita GPS ni se vuelve a localizar al reiniciar. Datos de Open-Meteo (https://open-meteo.com/, CC BY 4.0), actualización cada 20 minutos, reintento a los cinco minutos si falla y retirada del dato con más de dos horas. El lateral mantiene su diseño de portada/campana.

0.4.15: hora y temperatura usan el mismo cuerpo y peso, con grupo centrado según su ancho real e icono ajustado ópticamente. Clima tiene pestaña propia en Ajustes; detecta la zona al activar por primera vez y permite activar/desactivar directamente una zona ya confirmada.

La 0.4.15 recupera el orden de la barra si una ventana de pantalla completa queda por encima y Ocultar en pantalla completa está desactivado, sin activarla ni moverla. El autoocultado y Ocultar un rato siguen siendo independientes. Pantalla completa exclusiva y la reproducción concreta en LoL requieren prueba del tester.

0.4.16: campana de notificaciones con silueta propia más grande, rellena cuando hay avisos sin leer y alineada con el contenido. Contador más legible, área de clic que cubre toda la campana y ayuda con el número exacto al pasar el cursor. El lateral comparte el icono; sin animación ni temporizadores adicionales.


0.4.17: campana, contador, nombre de aplicación e iconos de reemplazo usan tonos neutros coherentes con cualquier acento. Navegación con selección translúcida y texto claro. Apariencia → Extensión del color ofrece Discreta, Equilibrada, Amplia y Toda la barra; conserva las preferencias existentes y no añade captura del escritorio ni temporizadores. El acabado de navegación no implementa refracción óptica Liquid Glass.


0.4.18: hover y pulsación de todas las pestañas comparten la superficie translúcida de la selección. Las ayudas emergentes usan fondo oscuro y texto claro, conservando el estilo de Windows en alto contraste.


0.4.19: los logos de notificaciones se encuadran por su contenido visible, eliminando márgenes transparentes excesivos y conservando proporciones y transparencia. Mismo encuadre en aviso compacto y lista; se solicita una imagen local de mayor resolución y el aviso reserva 28 DIP. Normalización al cargar, conservada en caché, sin trabajo adicional por frame.


0.4.20: Notificaciones pasa a una lista de ancho completo con logo, aplicación, título, resumen e indicación Sin leer. Un clic o Enter abre una lectura amplia dentro de la misma barra; Volver/Esc recupera la selección y el desplazamiento. Las acciones individuales quedan en la lectura, las generales en Más. Se conservan búsqueda, filtros, privacidad y estados de permiso; sin nuevas ventanas ni procesos.


0.4.21: Copias comparte la lista a todo el ancho y el lector de Notificaciones, con texto e imágenes, apertura con clic/Enter y regreso con Volver/Esc. Bandeja pasa a llamarse Guardados en la interfaz: conserva textos, enlaces y referencias a archivos hasta retirarlos; los recordatorios son opcionales. Copias sigue siendo un historial automático de sesión. El cambio de nombre conserva archivos de datos, perfiles y contenido guardado.


0.4.22: el instalador reconoce y conserva todos los niveles de extensión del color al cambiar la elección de letras. Conserva los demás ajustes de privacidad e interacción. La comprobación de reinstalación y recuperación cubre también los archivos de Guardados, recordatorios, temporizador, posición y clima con perfiles temporales y registro simulado; el inicio de sesión real y los dispositivos físicos siguen requiriendo prueba manual.
