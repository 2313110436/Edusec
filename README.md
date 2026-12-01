# EduSec & Thinky

Plataforma educativa de **Matemáticas de Secundaria (1.º a 5.º grado)** que combina clases digitales interactivas (**EduSec**) con cuestionarios individuales y competencias multijugador en tiempo real (**Thinky** y **Thinky Party**).

---

## Características principales

- **EduSec (Clase Digital)**: Lecciones estructuradas por grado y tema renderizadas en Markdown con soporte para fórmulas matemáticas LaTeX mediante **KaTeX**, tabla de contenidos automática y descarga de guías en PDF por tema o libro completo por grado.
- **Thinky (Práctica Individual)**: Cuestionarios autocalificados por tema con retroalimentación inmediata y escala de calificación configurable.
- **Thinky Party (Modo Multijugador en Vivo)**:
  - **Vista de Profesor (`thinky_admin.html`)**: Creación de salas con código único, detección automática de IP en red local (LAN) para compartir enlace en aula, control de lobby, temporizador por pregunta, pausa/reanudación, podio parcial/final y exportación de resultados a Excel (`.xlsx`).
  - **Vista de Estudiante (`thinky_party.html`)**: Unión mediante código de sala, respuestas en tiempo real vía WebSockets, puntuación con racha y tabla de posiciones.

---

## Arquitectura y tecnologías

| Capa | Tecnología |
| --- | --- |
| **Backend** | Rust (`axum` 0.7 con WebSockets, `tokio`, `tower-http`, `serde`, `rust_xlsxwriter`, `local-ip-address`) |
| **Frontend** | HTML5, CSS3 y JavaScript vanilla (`marked` y `KaTeX` vía CDN para renderizado matemático) |
| **Contenido** | Archivos estáticos en `data/` (`topics.json`, `.md`, `.json`, `.pdf`) y `books/` (`Matematicas_G1.pdf` – `Matematicas_G5.pdf`) |
| **Despliegue** | Docker multi-etapa (`rust:1-slim` → `debian:bookworm-slim`) y configuración para Render (`render.yaml`) |

---

## Estructura del proyecto

```text
.
├── backend/
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs        # Servidor Axum, rutas REST, WebSockets y archivos estáticos
│       ├── content.rs     # Carga y resolución de catálogo, temas (MD/JSON/PDF) y libros
│       ├── models.rs      # Estructuras de datos (catálogo, quizzes, salas, API)
│       └── rooms.rs       # Lógica de salas en tiempo real, temporizadores y export Excel
├── frontend/
│   ├── index.html         # Portada y catálogo de grados/temas
│   ├── EduSec.html        # Visor de clase digital (Markdown + KaTeX)
│   ├── thinky.html        # Práctica individual
│   ├── thinky_admin.html  # Panel de anfitrión/profesor (Thinky Party)
│   ├── thinky_party.html  # Interfaz de jugador/estudiante (Thinky Party)
│   ├── css/styles.css
│   └── js/common.js
├── data/
│   ├── topics.json        # Índice maestro de grados y temas
│   └── Grade1/ ... Grade5/
│       └── G{grado}T{tema}/
│           ├── G{grado}T{tema}.md
│           ├── G{grado}T{tema}.json
│           └── G{grado}T{tema}.pdf
├── books/
│   └── Matematicas_G1.pdf ... Matematicas_G5.pdf
├── Dockerfile
└── render.yaml
```

---

## Requisitos previos

- **Ejecución local**: [Rust y Cargo](https://www.rust-lang.org/tools/install) (edición 2021).
- **Ejecución en contenedor**: [Docker](https://www.docker.com/).

---

## Ejecución en local

1. Navega al directorio del backend y ejecuta el servidor:

   ```bash
   cd backend
   cargo run --release
   ```

2. Abre en tu navegador:
   - Local: `http://localhost:3000`
   - Red local (LAN): el servidor imprimirá en consola la IP detectada (ej. `http://192.168.x.x:3000`) para que los estudiantes puedan conectarse desde sus dispositivos en la misma red.

> El servidor resuelve automáticamente las carpetas `data/`, `books/` y `frontend/` tanto desde la raíz del proyecto como desde `backend/`.

---

## Ejecución con Docker

Construye y ejecuta la imagen desde la raíz del repositorio:

```bash
docker build -t edusec-thinky .
docker run -p 10000:10000 edusec-thinky
```

Luego accede a `http://localhost:10000`.

---

## Despliegue en Render

El repositorio incluye [`render.yaml`](render.yaml) configurado con `runtime: docker`, puerto `10000` y verificación de estado en `/api/health`. Basta con conectar el repositorio en Render como *Blueprint* o *Web Service* con Docker.

---

## Variables de entorno

| Variable | Descripción | Valor por defecto (local) | Valor en Docker / Render |
| --- | --- | --- | --- |
| `PORT` | Puerto HTTP de escucha | `3000` | `10000` |
| `DATA_DIR` | Ruta al directorio de temas y `topics.json` | `./data` o `../data` | `/app/data` |
| `BOOKS_DIR` | Ruta al directorio de libros PDF | `./books` o `../books` | `/app/books` |
| `FRONTEND_DIR` | Ruta a los archivos estáticos web | `./frontend` o `../frontend` | `/app/frontend` |
| `RUST_LOG` | Nivel de logs (`tracing_subscriber`) | `edusec_backend=info,tower_http=info` | — |

---

## Endpoints principales

### API REST

- `GET /api/health` — Estado del servicio (`{"status": "ok"}`).
- `GET /api/server-info` — IP local (LAN) y puerto del servidor.
- `GET /api/topics` — Catálogo de grados y temas con indicadores de disponibilidad (`has_md`, `has_json`, `has_pdf`, `has_book`).
- `GET /api/topics/:id/md` — Contenido Markdown de un tema (ej. `G1T5`).
- `GET /api/topics/:id/quiz` — Preguntas públicas del cuestionario del tema.
- `POST /api/topics/:id/grade` — Evalúa las respuestas enviadas en modo práctica individual.
- `GET /api/topics/:id/pdf` — Descarga el PDF del tema.
- `GET /api/books/:grade` — Descarga el libro PDF del grado (`1` a `5`).
- `POST /api/rooms` — Crea una sala multijugador de Thinky Party.
- `GET /api/rooms/:code/validate` — Verifica si una sala existe y está disponible.
- `GET /api/rooms/:code/export` — Descarga el reporte de resultados de la sala en formato Excel (`.xlsx`).

### WebSockets

- `GET /ws/host/:code` — Canal de control en tiempo real para el profesor/anfitrión.
- `GET /ws/player/:code` — Canal en tiempo real para cada jugador/estudiante.
