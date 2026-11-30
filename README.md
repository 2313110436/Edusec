# EduSec & Thinky

EduSec es una plataforma educativa diseñada para mejorar la comprensión de las matemáticas en estudiantes de 1.º a 5.º de secundaria.

El proyecto está compuesto por dos aplicaciones:

- **EduSec:** permite a los estudiantes consultar clases digitales completas, buscar temas de matemáticas y descargar materiales de estudio en PDF.
- **Thinky:** plataforma interactiva inspirada en Kahoot que permite practicar matemáticas individualmente o participar en competencias grupales organizadas por profesores.

## Estructura del proyecto

```text
EduSec/
├── backend/
├── frontend/
│   ├── index.html
│   ├── EduSec.html
│   ├── thinky.html
│   ├── thinky_party.html
│   └── thinky_admin.html
│
├── data/
│   ├── topics.json
│   ├── grade1/
│   ├── grade2/
│   ├── grade3/
│   ├── grade4/
│   └── grade5/
│
├── books/
│   ├── Matematicas_G1.pdf
│   ├── Matematicas_G2.pdf
│   ├── Matematicas_G3.pdf
│   ├── Matematicas_G4.pdf
│   └── Matematicas_G5.pdf
│
├── example_G1T5/
└── README.md
```

## Organización de los datos

Los contenidos educativos estarán almacenados en `/data`, organizados por grado y tema.

Cada tema tendrá una carpeta con el formato `G[número de grado]T[número de tema]`.

Ejemplo:

```text
data/
├── topics.json
└── grade1/
    ├── G1T1/
    │   ├── G1T1.md
    │   ├── G1T1.json
    │   └── G1T1.pdf
    │
    └── G1T2/
        ├── G1T2.md
        ├── G1T2.json
        └── G1T2.pdf
```

- **topics.json:** contiene los grados, temas y subtemas.
- **Markdown (.md):** contiene las explicaciones completas de cada tema.
- **JSON (.json):** contiene las preguntas utilizadas por Thinky.
- **PDF (.pdf):** contiene el material de clase descargable.

Los libros completos estarán almacenados en `/books`, utilizando el formato `Matematicas_G[número de grado].pdf`.

La carpeta `example_G1T5` contiene ejemplos de las estructuras Markdown y JSON y será eliminada después del desarrollo.

## Ejecución local

### Requisitos

- Rust y Cargo instalados.
- Navegador web moderno.
- Computadora y teléfono conectados a la misma red Wi-Fi o LAN.

### 1. Ejecutar el backend

Abrir una terminal en la carpeta del proyecto:

```bash
cd backend
cargo run
```

El servidor deberá escuchar en `0.0.0.0` para permitir conexiones desde otros dispositivos de la red local.

### 2. Acceder desde la computadora

Abrir el navegador y acceder a:

```text
http://localhost:3000
```

El puerto `3000` es un ejemplo y deberá coincidir con el configurado en el backend.

### 3. Acceder desde un teléfono

Obtener la dirección IPv4 local de la computadora.

**Windows:**

```bash
ipconfig
```

**Linux:**

```bash
hostname -I
```

Luego, desde el teléfono conectado a la misma red, ingresar a:

```text
http://192.168.1.100:3000
```

Reemplazar `192.168.1.100` por la dirección IP real de la computadora.

Si no funciona, comprobar que el firewall permita conexiones entrantes al puerto del servidor y que el router no tenga aislamiento entre dispositivos Wi-Fi.

## Despliegue

Cuando el desarrollo esté terminado, el proyecto se desplegará en [Render](https://render.com/).

El backend deberá configurarse para:

- Escuchar en `0.0.0.0`.
- Utilizar el puerto proporcionado mediante la variable de entorno `PORT`.
- Mantener correctamente las rutas de los archivos educativos.
- Permitir conexiones WebSocket mediante HTTPS/WSS.
- Utilizar almacenamiento persistente cuando sea necesario conservar archivos o resultados entre reinicios.