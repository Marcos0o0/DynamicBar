# Nunvi

Nunvi, antes DynamicBar: barra nativa para Windows, escrita en Rust y publicada bajo **GPL-3.0-only**. Copyright (C) 2026 [Marcos0o0](https://github.com/Marcos0o0). Puedes usar, modificar y distribuir la app bajo los términos de [GPLv3](LICENSE). Se proporciona sin garantía.

Beta **0.4.0** para Windows x64 con música y letra sincronizada, temporizador/Pomodoro, Bandeja, recordatorios, Copias opcionales y controles del equipo. El nombre visible y el acceso de Inicio son Nunvi; los nombres internos de instalación, perfil, ejecutable y canal permanecen estables para actualizar sin perder datos. El repositorio conserva su URL anterior.

**Avisos de otras apps:** Activar recepción consulta o solicita permiso de Windows desde la UI. El EXE permite intentar la recepción sin identidad de paquete, como el puente de Electron; si no hay suscripción a eventos utiliza consulta cada tres segundos, solo mientras está activado. Windows puede denegar el acceso o no admitirlo en ese equipo; la recepción real sigue pendiente de prueba manual. No se leen avisos en la demo ni al abrir la sección sin activar. El historial anterior se ignora y el contenido está oculto inicialmente.

Incluye distribución lateral de Música, confirmaciones de copia centradas, metadatos de producto/versión de Windows y elección de consultas a LRCLIB en instalación y Ajustes. La firma digital sigue pendiente. La variante con identidad de paquete es opcional y experimental; su registro sí requiere MSIX firmado de confianza. [Preparación, registro y límites](packaging/NOTIFICATIONS.md).

## Letras

La vista abierta muestra anterior, actual y siguiente; la barra cerrada conserva solo la actual. El realce es tenue, la transición dura 180 ms y se omite con movimiento reducido. Sin letra sincronizada se muestra título y artista.

## Compilar y comprobar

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
