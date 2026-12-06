# Notificaciones de Windows: candidata con identidad

Ruta opcional con identidad de paquete: preparación local, sin firma de confianza ni registro validados. La beta Nunvi 0.4.0 también permite intentar la recepción desde el EXE sin paquete, con permiso explícito de Windows y consulta cada tres segundos si los eventos no están disponibles. La compatibilidad depende del equipo y debe probarse; la ausencia de identidad no bloquea de antemano Activar recepción. Los pasos siguientes corresponden únicamente a la variante empaquetada.

1. Preparar con `Prepare-Notification-Package.ps1 -Publisher 'CN=...' -Pack`. Usar el Subject real del certificado elegido. Solo se modifica una copia del EXE.
2. Firmar ambos EXE (Setup y preparado) y el MSIX con un certificado de confianza cuyo Subject coincida. No se distribuyen claves privadas ni se importan certificados desde estos scripts. Antes de publicar hay que aumentar la versión y regenerar: no sustituir 0.3.0 por otros bytes.
3. Usar `DynamicBar-Setup.exe --install`, conservando el instalador existente. Este EXE todavía no tiene identidad y puede ejecutarse antes del registro. No ejecutar directamente el EXE con identidad sin registrar su paquete. Cerrar DynamicBar antes del paso siguiente.
4. Registrar una vez para el usuario con `powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\Register-Notification-Identity.ps1 -Package .\DynamicBar-Identity-signed.msix -InstallDirectory "$env:LOCALAPPDATA\Programs\DynamicBarNative"`. Conservar `DynamicBar.exe`, `Assets` y `core.ps1` junto al script y al MSIX. Se comprueban firmas e identidad antes de sustituir el EXE y registrar. Si falla el registro se recupera el EXE anterior.
5. Abrir desde el acceso habitual y pulsar Activar recepción en Avisos. Solo ahí se pide permiso. Registrar identidad no equivale a concederlo. Aceptación, denegación, revocación y recepción real requieren prueba manual.

El paquete usa ubicación externa: el EXE queda en su carpeta actual y conserva el perfil y actualizador. El registro inicial es un paso separado de esta candidata; todavía no es un asistente de un solo clic. No se registra automáticamente ni se cambia el canal privado.

## Actualizaciones

Los EXE futuros deben conservar Name/Publisher/ApplicationId. Preparar identidad, firmar, y después generar tamaño/SHA256 y manifiesto con `./package-release.ps1 -SkipBuild -PreparedExecutable <EXE preparado y firmado>`.

El actualizador nuevo rechaza, antes de cerrar o reemplazar la app, un EXE que perdería la identidad de la instalación actual. La recuperación mantiene el mismo registro. La transición inicial desde una beta antigua usa Setup y el script del paquete inicial; su actualizador antiguo aún no contiene esta protección.

La comprobación de versión/self-check de una descarga con identidad se hace en una copia temporal cuyo manifiesto no pide activación de paquete. Windows puede rechazar el EXE original antes del registro o fuera de la ubicación externa. Solo se ejecutan los modos de diagnóstico, sin perfil real. El EXE firmado de la descarga no se altera y su hash se conserva para la instalación. La copia se elimina al terminar.

Cambiar Publisher, Name, ApplicationId, capacidades o ubicación requiere una migración explícita. Ante un fallo de registro se conserva el registro previo; nunca se desregistra para reintentar automáticamente.

Si Windows bloquea además la restauración del EXE, se conserva `DynamicBar.exe.previous` y el error lo indica. No borres esa copia. Con la barra cerrada se puede recuperar mediante `Restore-Previous` de `core.ps1`; se debe revisar primero el motivo del bloqueo.

## Retirada

Con la app cerrada, identificar el paquete del usuario con `Get-AppxPackage -Name DynamicBar.NativePreview`, comprobar Publisher y retirar únicamente su `PackageFullName` exacto con `Remove-AppxPackage`. No usar AllUsers ni comodines. Después seguir UNINSTALL.md. Quitar identidad no borra el perfil local ni los archivos originales.

Fuentes: [ubicación externa](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/grant-identity-to-nonpackaged-apps), [permiso del listener](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/notification-listener).
