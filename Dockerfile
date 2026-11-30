# Multi-stage Dockerfile for Render.com deployment
FROM rust:1.85-slim AS builder
WORKDIR /app/backend
COPY backend/Cargo.toml backend/Cargo.lock* ./
COPY backend/src ./src
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/backend/target/release/edusec-backend /app/edusec-backend
COPY frontend ./frontend
COPY data ./data
COPY books ./books

ENV PORT=10000
ENV DATA_DIR=/app/data
ENV BOOKS_DIR=/app/books
ENV FRONTEND_DIR=/app/frontend

EXPOSE 10000
CMD ["/app/edusec-backend"]
