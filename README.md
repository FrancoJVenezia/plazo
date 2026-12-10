# Plazo

Aplicación nativa de escritorio para Windows, escrita en **Rust** puro sobre Win32 + GDI+, pensada para abrirse y cerrarse de forma instantánea y recordar tus pendientes a **corto plazo** (ej. *Sacar a Mora @Hoy*) y **mediano plazo** (ej. *Libros para leer @Enero*).

## Características

- **Apertura y cierre instantáneos**: binario nativo sin WebView ni Electron, con consumo mínimo de RAM.
- **Corto y mediano plazo lado a lado**: vista unificada de dos columnas (o enfocada por pestaña: `Todo`, `Corto`, `Mediano`).
- **Etiquetas de cuándo (`@tag`)**: escribí `"Sacar a Mora @Hoy"` o usá el campo **Cuándo** para etiquetar fácilmente (`Hoy`, `Mañana`, `Enero`, etc.).
- **Edición rápida y drag & drop**: doble clic para editar en línea, arrastrá tareas para reordenar o mover entre **Corto** y **Mediano plazo**.
- **Deshacer (`Ctrl+Z`)**: historial de hasta 50 acciones en memoria.
- **Tema oscuro y claro**: detecta el tema de Windows automáticamente al iniciar por primera vez y podés alternarlo en cualquier momento (`Ctrl+T`).
- **Instancia única**: si ya está abierta, volver a ejecutarla trae la ventana al frente.

## Atajos de teclado

| Atajo | Acción |
|---|---|
| `Enter` | Agregar tarea / confirmar edición |
| `Tab` | Saltar entre título y campo *Cuándo* |
| `Ctrl + 1` / `Ctrl + 2` | Elegir plazo al agregar (*Corto* / *Mediano*) |
| `Alt + 1` / `Alt + 2` / `Alt + 3` | Cambiar vista (*Todo* / *Corto* / *Mediano*) |
| `Ctrl + T` | Cambiar entre tema oscuro y claro |
| `Ctrl + H` | Mostrar u ocultar tareas completadas |
| `Ctrl + Z` | Deshacer última acción |
| `Esc` | Limpiar texto o cerrar la aplicación al instante |
| `Ctrl + Q` | Cerrar la aplicación |

## Dónde se guardan tus tareas

- Por defecto en `%APPDATA%\Plazo\tasks.json` (con guardado atómico para evitar corrupción).
- **Modo portable**: si colocás un archivo `tasks.json` junto a `plazo.exe`, usará ese archivo directamente.

## Tip: Atajo global de Windows (`Ctrl+Alt+T`)

1. Hacé clic derecho en `plazo.exe` → **Crear acceso directo**.
2. Mové el acceso directo al Escritorio o al Menú Inicio (`shell:programs`).
3. Clic derecho en el acceso directo → **Propiedades** → campo **Tecla de método abreviado** → presioná `Ctrl + Alt + T` → **Aceptar**.

Con eso podés abrir o traer al frente **Plazo** en milisegundos desde cualquier lugar, anotar algo y cerrarlo con `Esc`.

## Compilación

```powershell
cargo test
cargo build --release
```

El ejecutable queda en `target\release\plazo.exe`.
