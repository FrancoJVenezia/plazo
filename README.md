# Plazo

Aplicación nativa de escritorio para Windows, escrita en **Rust** puro sobre Win32 + GDI+, pensada para abrirse y cerrarse al instante y anotar tus pendientes con cero fricción.

## Qué hace diferente a Plazo

- **Captura inteligente en lenguaje natural**: escribí directo *"Sacar a Mora hoy"* o *"Libros para leer en enero"* en un solo campo y **Plazo** detecta automáticamente cuándo es y si va a **Pronto** o **Más adelante**.
- **Estado *En curso (Haciendo)***: destacá lo que estás haciendo ahora mismo con `Shift + Enter` al agregar, clic derecho sobre una tarea o el botón `▶`.
- **Fluidez 60 FPS sin consumo en reposo**: animaciones suaves al agregar, completar, pasar el cursor y cambiar de pestaña; el timer se detiene automáticamente cuando la UI queda quieta (0% CPU en reposo).
- **Edición rápida y drag & drop**: doble clic para editar en línea, arrastrá tareas para reordenarlas o moverlas entre **En curso**, **Pronto** y **Más adelante**.
- **Instancia única y guardado atómico**: guarda tus tareas en `%APPDATA%\Plazo\tasks.json` (o en modo portable si ponés un `tasks.json` junto a `plazo.exe`).

## Atajos de teclado

| Atajo | Acción |
|---|---|
| `Enter` | Agregar tarea / confirmar edición |
| `Shift + Enter` | Agregar directamente a **En curso (Haciendo)** |
| `Tab` | Alternar plazo manual (`Auto` → `Pronto` → `Más adelante`) |
| `↑` / `↓` + `Space` | Navegar tareas y marcar como hecha (con el campo vacío) |
| `Ctrl + 1` / `Ctrl + 2` | Fijar plazo (`Pronto` / `Más adelante`) |
| `Alt + 1` / `Alt + 2` / `Alt + 3` | Cambiar filtro (`Todo` / `Pronto` / `Más adelante`) |
| `Ctrl + T` | Cambiar entre tema oscuro y claro |
| `Ctrl + H` | Mostrar u ocultar sección de completadas |
| `Ctrl + Z` | Deshacer última acción (hasta 50 pasos) |
| `Esc` | Limpiar texto o cerrar la aplicación al instante |
| `Ctrl + Q` | Cerrar la aplicación |

## Compilación

```powershell
cargo test
cargo build --release
```

El ejecutable queda en `target\release\plazo.exe`.
