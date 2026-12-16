# Code signing policy

Estado al 16 de diciembre de 2026: preparación, sin firma de producción ni solicitud aceptada por SignPath Foundation registrada en el proyecto. Las betas publicadas hasta la 0.4.24 no están firmadas. La candidata local 0.4.25 también se prepara sin firma de producción. Abrir el código no implica aprobación del servicio.

La candidata de notificaciones con ubicación externa ya dispone de preparación, comprobación de identidad en actualizaciones y helper de registro. Sigue sin firma ni registro validado. El Publisher debe coincidir exactamente con el Subject del certificado definitivo; la identidad de desarrollo no se publica como editor de producción. [Flujo y límites](packaging/NOTIFICATIONS.md).

Responsable propuesto de mantenimiento, revisión y aprobación de entregas: [Marcos0o0](https://github.com/Marcos0o0). Cada firma de producción debe aprobarla el responsable; no se firma código de contribuciones no revisadas. No se almacenan claves de publicación en el repositorio.

## Preparación completada

- Licencia GPL-3.0-only aplicada; texto completo en LICENSE y metadatos en Cargo.toml.
- Metadatos PE de producto y versión comprobados mediante FileVersionInfo; incluidos desde 0.4.0 y comprobados de nuevo en 0.4.1. app.manifest no sustituye VERSIONINFO.
- Workflow comprobado para el commit 0.4.0: [ejecución completada](https://github.com/Marcos0o0/DynamicBar/actions/runs/47586203725). La 0.4.1 se verificó localmente y se entregó como ZIP con fuente; no se afirma CI de cambios aún sin publicar.
- Privacidad visible y elección de LRCLIB incluidas en el instalador y Ajustes desde Nunvi 0.4.0. Ver [PRIVACY.md](PRIVACY.md).

## Requisitos pendientes

- Verificar autenticación multifactor en las cuentas GitHub/SignPath del responsable; no se piden contraseñas ni códigos en el chat.
- Solicitar SignPath y esperar revisión; el servicio puede exigir trayectoria verificable. No hay aprobación ni certificado garantizados.
- Después de su aceptación, instalar su integración y configurar proyecto, política, aprobador y secreto de envío en GitHub.
- Verificar la firma devuelta, generar tamaño/SHA256 después de firmar y publicar una nueva versión. No sustituir las versiones ya distribuidas con otros bytes.

Requisitos oficiales: https://signpath.org/terms.html y https://docs.signpath.io/trusted-build-systems/github. La atribución de proveedor de firma se añadirá cuando el servicio sea concedido.
