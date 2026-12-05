# Privacidad — borrador de la versión nativa

DynamicBar guarda sus ajustes y datos locales en %LOCALAPPDATA%\DynamicBarNativePreview. La captura de Copias es opcional. El contenido del portapapeles, archivos guardados en Bandeja y recordatorios no se sube a un servicio de DynamicBar. Las referencias de archivos apuntan al original.

## Consultas de letras

La beta 0.3.0 consulta automáticamente LRCLIB (https://lrclib.net/) cuando dispone de una canción compatible. Envía título, artista y duración para buscar la letra; el servicio también recibe los datos normales de una conexión HTTPS, incluida la dirección IP y el identificador del cliente. El identificador incluye la URL pública de contacto del proyecto. No requiere cuenta de música ni contraseña.

**Código local posterior a 0.3.0:** el instalador muestra esta información y permite desmarcar las consultas antes de iniciar la app. Ajustes → Consultar letras en LRCLIB cambia la elección después. Desactivarlo cancela consultas pendientes y reintentos; una solicitud que ya salió puede terminar, y no se puede retirar la información ya enviada. Música, controles y título/artista siguen disponibles. La beta 0.3.0 publicada aún no incluye este control.

La elección se guarda junto a los ajustes en el formato DBPREFS3. Al migrar ajustes anteriores se conserva una copia local en preferences-backups. Las versiones antiguas que no conocen este formato no ofrecen el control de LRCLIB; no se da por comprobado que una vuelta manual a esas versiones respete la elección nueva.

LRCLIB es un servicio externo; DynamicBar no controla su retención ni sus registros. Información del proveedor: https://lrclib.net/. Las consultas se realizan directamente desde el equipo, no mediante un servidor propio de DynamicBar.

## Actualizaciones

La búsqueda es manual. El actualizador contacta con el canal privado de Cloudflare del mantenedor y envía la clave de beta en la cabecera de autorización. Guarda la clave cifrada con DPAPI para el usuario actual de Windows. Solo descarga una versión cuando el usuario solicita instalarla.

Abrir enlaces o archivos entrega esa acción a Windows y a la aplicación asociada, que puede tener sus propias conexiones y políticas. Avisos externos de Windows está deshabilitado para esta beta EXE.
