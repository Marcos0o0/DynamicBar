# Code signing policy

Estado: preparación, sin firma de producción ni solicitud aceptada por SignPath Foundation. Los ejecutables 0.3.0 publicados anteriormente no están firmados. Abrir el código no implica aprobación del servicio.

Responsable propuesto de mantenimiento, revisión y aprobación de entregas: [Marcos0o0](https://github.com/Marcos0o0). Cada firma de producción debe aprobarla el responsable; no se firma código de contribuciones no revisadas. No se almacenan claves de publicación en el repositorio.

## Requisitos pendientes

- Licencia GPL-3.0-only aplicada; texto completo en LICENSE y metadatos en Cargo.toml.
- Verificar autenticación multifactor en las cuentas GitHub/SignPath del responsable.
- Añadir metadatos PE de producto y versión al EXE; app.manifest no sustituye VERSIONINFO.
- Comprobar el workflow de GitHub Actions que compila y almacena el artefacto sin firma en runners alojados por GitHub.
- Mostrar privacidad en instalación y permitir desactivar el envío de metadatos de canciones a LRCLIB. Ver [PRIVACY.md](PRIVACY.md).
- Solicitar SignPath y esperar revisión; el servicio puede exigir trayectoria verificable. No hay aprobación ni certificado garantizados.
- Después de su aceptación, instalar su integración y configurar proyecto, política, aprobador y secreto de envío en GitHub.
- Verificar la firma devuelta, generar tamaño/SHA256 después de firmar y publicar una nueva versión. No sustituir 0.3.0 con otros bytes.

Requisitos oficiales: https://signpath.org/terms.html y https://docs.signpath.io/trusted-build-systems/github. La atribución de proveedor de firma se añadirá cuando el servicio sea concedido.
