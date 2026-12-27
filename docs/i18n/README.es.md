<p align="center">
  <img src="../icon.png" width="104" height="104" alt="Icono de Wisply">
</p>

<h1 align="center">Wisply</h1>

<p align="center"><b>Stop stacking plugins.</b></p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.de.md">Deutsch</a> · <b>Español</b> ·
  <a href="README.zh-CN.md">简体中文</a> · <a href="README.ja.md">日本語</a>
</p>

Wisply es un solo programa para tu app de IA (Claude Code, Codex, Cursor y 10 más). Le da a la IA tu navegador real,
con tus sesiones iniciadas, y las apps de tu ordenador como unas pocas líneas de texto en lugar de capturas de
pantalla. Además trae lo que normalmente instalarías como plugins separados: memoria, un mapa del código, logs
cortos, vídeos e investigación en la web.

## Lo que reemplaza

| Tarea | Normalmente | Con Wisply |
|---|---|---|
| Ver páginas web y hacer clic | una herramienta de navegador con capturas | `wisply open`, `snap`, `click` |
| Recordar entre sesiones | un plugin de memoria | `wisply recall`, `remember` |
| Encontrar código | una herramienta de mapa de código | `wisply code` |
| Logs largos | un compresor de logs | automático (Headroom) |
| Vídeos | una herramienta de vídeo | `wisply frames` |
| Investigación | una herramienta de investigación | `wisply research` |

Además: responder desde el móvil a lo que pregunta Claude y manejar el PC desde allí, leer bases de datos, volver a
probar tus páginas después de cada cambio, renombrar código con seguridad en todo el proyecto y crear modelos 3D a
partir de unas líneas de texto. Todo de un vistazo (en inglés): [docs/features.md](../features.md).

## La ventana

`wisply ui` la abre: proyectos, notas, tareas, consumo de tokens y novedades sobre modelos de IA. En Windows también
lleva tus sesiones de IA con Claude, Codex y otros programas, como un chat: leer, escribir o hablar, responder a las
preguntas con un clic, cambiar de modelo y ver cuánto has gastado de tu límite.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../window-dark.png">
  <img src="../window-light.png" width="880" alt="La ventana con sesiones de Claude y Codex, con datos de ejemplo">
</picture>

## Medido

Ver una página: ~15.850 tokens con capturas, ~440 con Wisply (−97 %). Un vídeo de 14 minutos: ~14.100 frente a ~518
(−96 %). Cada número se puede repetir: `wisply bench`, `wisply bench --real`, `wisply bench stack`. Todas las tablas
están en el [README en inglés](../../README.md#the-numbers).

## Inicio rápido

Dale a tu IA el enlace a esta página y dile *«configúralo»*. Te hace unas preguntas para hacer clic (tu nombre, tu
idioma, qué puede hacer sola) y se encarga de todo lo demás. También puedes ejecutar tú la línea de tu sistema:

**Windows, como una app normal:** descarga
[Wisply-Setup.exe](https://github.com/QDHShamiro/Wisply/releases/latest/download/Wisply-Setup.exe) y ábrelo. Al
terminar se abre la ventana; después pulsa la tecla Windows y escribe *Wisply*. Se actualiza solo. El archivo no tiene
firma de pago, así que Windows puede preguntar una vez: *Más información* y luego *Ejecutar de todas formas*.

**Windows** (PowerShell o Git Bash)

```
curl.exe -fsSLO https://github.com/QDHShamiro/Wisply/releases/latest/download/wisply.exe; ./wisply.exe setup
```

**macOS**

```
curl -fsSLo wisply https://github.com/QDHShamiro/Wisply/releases/latest/download/wisply-macos && chmod +x wisply && ./wisply setup
```

**Linux**

```
curl -fsSLo wisply "https://github.com/QDHShamiro/Wisply/releases/latest/download/wisply-linux-$(uname -m | sed 's/x86_64/x64/;s/aarch64/arm64/')" && chmod +x wisply && ./wisply setup
```

O como plugin en Claude Code:

```
/plugin marketplace add QDHShamiro/Wisply
/plugin install wisply@wisply
/wisply:setup
```

El comando te pregunta primero, en ventanas para hacer clic, cómo quieres trabajar y después lo configura todo solo.

Otras apps: [Install](../../README.md#install).

## Qué necesitas

Windows 10/11, macOS o Linux · Brave, Chrome, Edge o Firefox · una app de IA con MCP. Sin Python, sin
Node, sin cuenta.

## Seguridad

Las webs de bancos y pagos son solo de lectura, los botones de comprar, pagar y borrar necesitan `--yes`, y el texto
oculto de las páginas nunca llega al modelo. Más en [SECURITY.md](../../SECURITY.md).

Esta traducción es corta. La versión completa y actual es el [README en inglés](../../README.md). Licencia: Apache 2.0.
