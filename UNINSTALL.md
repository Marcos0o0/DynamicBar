# Desinstalar Nunvi nativo

1. Si activaste Inicio con Windows, desactívalo primero desde el control de Nunvi.
2. Sal de Nunvi desde su icono de bandeja y cierra también las demos.
   Si registraste la candidata de identidad de notificaciones, retira primero el paquete exacto de tu usuario siguiendo [la guía de identidad](packaging/NOTIFICATIONS.md#retirada). No uses AllUsers ni elimines paquetes con comodines.
3. Abre %LOCALAPPDATA%\Programs y elimina únicamente la carpeta DynamicBarNative.
4. Abre la carpeta de programas del menú Inicio de tu usuario y elimina el acceso Nunvi y, si permanece de una versión anterior, DynamicBar nativo.

Puedes conservar %LOCALAPPDATA%\DynamicBarNativePreview para mantener ajustes, Bandeja y datos del actualizador. Si deseas retirar también esos datos, respalda primero lo que quieras conservar y elimina únicamente esa carpeta con la app cerrada. Las referencias de archivos guardadas en Bandeja no son copias de los originales.

Estas instrucciones corresponden a la instalación nativa por usuario; no se ha ejecutado ninguna desinstalación al preparar esta publicación.
