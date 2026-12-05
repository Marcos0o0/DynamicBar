# DynamicBar

Versión nativa de DynamicBar para Windows, escrita en Rust y publicada bajo **GPL-3.0-only**. Copyright (C) 2026 [Marcos0o0](https://github.com/Marcos0o0). Puedes usar, modificar y distribuir la app bajo los términos de [GPLv3](LICENSE). Se proporciona sin garantía.

Barra para Windows x64 con música y letra sincronizada, temporizador/Pomodoro, Bandeja, recordatorios, Copias opcionales y controles del equipo. Esta rama contiene cambios posteriores a la beta privada 0.3.0; la versión publicada conserva sus archivos originales. Avisos externos de Windows no está disponible en esa entrega EXE.

Se prepara una variante con identidad de paquete y ubicación externa para habilitar Avisos conservando la instalación y el actualizador. Incluye rechazo de actualizaciones que perderían la identidad. El registro inicial sigue siendo separado y requiere un MSIX firmado de confianza; todavía no se anuncia recepción real validada. [Preparación, registro y límites](packaging/NOTIFICATIONS.md).

El desarrollo incorpora distribución lateral de Música, confirmaciones de copia centradas, metadatos de producto/versión de Windows y elección de consultas a LRCLIB en instalación y Ajustes. No constituye una nueva release ni una firma concedida.

## Letras · cambio en desarrollo

La vista abierta muestra anterior, actual y siguiente; la barra cerrada conserva solo la actual. El realce es tenue, la transición dura 180 ms y se omite con movimiento reducido. Este cambio aún no se ha publicado en el canal de beta 0.3.0.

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
