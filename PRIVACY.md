# Privacidad — Nunvi

Nunvi guarda sus ajustes y datos locales en %LOCALAPPDATA%\DynamicBarNativePreview. Desde 0.4.7, Copias captura automáticamente durante la sesión; puedes desactivarlo en Ajustes → Copias y notificaciones. No se importa el contenido previo al iniciar. El contenido del portapapeles, archivos de Guardados y recordatorios no se sube a un servicio de Nunvi. Las referencias de archivos apuntan al original.

## Consultas de letras

La beta 0.3.0 consulta automáticamente LRCLIB (https://lrclib.net/) cuando dispone de una canción compatible. Envía título, artista y duración para buscar la letra; el servicio también recibe los datos normales de una conexión HTTPS, incluida la dirección IP y el identificador del cliente. El identificador incluye la URL pública de contacto del proyecto. No requiere cuenta de música ni contraseña.

**Desde Nunvi 0.4.0:** el instalador muestra esta información y permite desmarcar las consultas antes de iniciar la app. Ajustes → Consultar letras en LRCLIB cambia la elección después. Desactivarlo cancela consultas pendientes y reintentos; una solicitud que ya salió puede terminar, y no se puede retirar la información ya enviada. Música, controles y título/artista siguen disponibles. La beta 0.3.0 publicada aún no incluye este control.

La elección se guarda junto a los ajustes en el formato DBPREFS4 desde 0.4.23 (antes DBPREFS3). Al migrar ajustes anteriores se conserva una copia local en preferences-backups. Las versiones antiguas que no conocen este formato no ofrecen el control de LRCLIB; no se da por comprobado que una vuelta manual a esas versiones respete la elección nueva.

LRCLIB es un servicio externo; Nunvi no controla su retención ni sus registros. Información del proveedor: https://lrclib.net/. Las consultas se realizan directamente desde el equipo, no mediante un servidor propio de Nunvi.

## Actualizaciones

Desde la 0.4.2, la app instalada comprueba novedades al minuto de iniciarse y después cada seis horas mientras está abierta, si hay una clave de beta guardada. Las ejecuciones directas y la demo no hacen esta consulta automática. Puedes buscar manualmente desde Ajustes. El actualizador contacta con el canal privado de Cloudflare del mantenedor y envía la clave de beta en la cabecera de autorización. Guarda la clave cifrada con DPAPI para el usuario actual de Windows. La comprobación automática solo consulta el anuncio de versión; no descarga el ejecutable ni instala una versión sin que el usuario lo solicite.

Abrir enlaces o archivos entrega esa acción a Windows y a la aplicación asociada, que puede tener sus propias conexiones y políticas. Notificaciones recibe automáticamente si Windows ya concedió permiso; si falta, abrir la sección solicita el permiso del sistema. Puedes desactivar la recepción desde Ajustes → Copias y notificaciones. Intenta suscribirse a eventos y, si no están disponibles, consulta cada tres segundos mientras la recepción está activa. Ignora el historial anterior, conserva solo avisos nuevos durante la sesión y muestra el contenido por defecto desde la 0.4.13. Ajustes → Uso → Ocultar contenido de avisos permite ocultarlo en la lista y en las vistas previas. Desactivar en Ajustes detiene la consulta. Windows puede denegar el acceso o no admitirlo en el equipo; la recepción real sigue pendiente de validación manual. La variante con identidad de paquete se prepara por separado y requiere firma de confianza para registrarse.

## Clima opcional

Desde 0.4.14, abrir Ajustes → Clima consulta ipwho.is para sugerir una zona aproximada a partir de la IP de conexión; el servicio recibe esa IP. Antes de activar el clima se confirma o corrige la zona. Buscar una ciudad envía el texto a geocoding-api.open-meteo.com. No usamos GPS ni la ubicación precisa de Windows, y la IP no se guarda. La zona confirmada y sus coordenadas aproximadas se guardan localmente en weather.db. No se repite la detección al iniciar.

Activar el clima permite consultar api.open-meteo.com con las coordenadas aproximadas (dos decimales), sin nombre ni cuenta, cada 20 minutos. Los proveedores también reciben los datos normales de HTTPS, incluida la IP de conexión. Desactivar detiene nuevas consultas y oculta el dato; una petición que ya haya salido puede terminar. La consulta inicial por IP también puede repetirse con Detectar zona. Datos de Open-Meteo, CC BY 4.0: https://open-meteo.com/ y https://open-meteo.com/en/terms.
