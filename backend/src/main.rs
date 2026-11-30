mod content;
mod models;
mod rooms;

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path as AxumPath, Query, State,
    },
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use content::{
    load_topic_markdown, load_topic_quiz, load_topics_catalog, parse_topic_id, resolve_book_file,
    resolve_topic_file, ContentPaths,
};
use futures_util::{SinkExt, StreamExt};
use models::{
    CreateRoomRequest, CreateRoomResponse, GradeResult, GradeSubmission, PublicQuestion,
    PublicQuizResponse, ValidateRoomResponse,
};
use rooms::{
    broadcast_answer_progress, broadcast_lobby_update, broadcast_pause_state, build_leaderboard,
    compute_remaining_ms, enter_final_podium, enter_podium, enter_reveal, generate_podium_excel,
    list_players, start_question, Player, RoomManager, RoomPhase, SubmittedAnswer,
    IDLE_TIMEOUT_SECONDS,
};
use serde::Deserialize;
use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Instant};
use tokio::sync::mpsc;
use tower_http::{cors::CorsLayer, services::ServeDir};
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    paths: ContentPaths,
    rooms: RoomManager,
}

fn resolve_default_dir(env_key: &str, folder_name: &str) -> PathBuf {
    if let Ok(val) = std::env::var(env_key) {
        return PathBuf::from(val);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let direct = cwd.join(folder_name);
    if direct.exists() {
        return direct;
    }
    let parent = cwd.join("..").join(folder_name);
    if parent.exists() {
        return parent;
    }
    direct
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "edusec_backend=info,tower_http=info".into()),
        )
        .init();

    let paths = ContentPaths {
        data_dir: resolve_default_dir("DATA_DIR", "data"),
        books_dir: resolve_default_dir("BOOKS_DIR", "books"),
        frontend_dir: resolve_default_dir("FRONTEND_DIR", "frontend"),
    };

    let state = Arc::new(AppState {
        paths: paths.clone(),
        rooms: RoomManager::new(),
    });

    let api_router = Router::new()
        .route("/api/health", get(health_handler))
        .route("/api/server-info", get(server_info_handler))
        .route("/api/topics", get(get_topics_handler))
        .route("/api/topics/:id/md", get(get_topic_md_handler))
        .route("/api/topics/:id/quiz", get(get_topic_quiz_handler))
        .route("/api/topics/:id/grade", post(grade_topic_quiz_handler))
        .route("/api/topics/:id/pdf", get(download_topic_pdf_handler))
        .route("/api/books/:grade", get(download_book_pdf_handler))
        .route("/api/rooms", post(create_room_handler))
        .route("/api/rooms/:code/validate", get(validate_room_handler))
        .route("/api/rooms/:code/export", get(export_room_excel_handler))
        .route("/ws/host/:code", get(ws_host_handler))
        .route("/ws/player/:code", get(ws_player_handler))
        .with_state(state);

    let app = api_router
        .fallback_service(ServeDir::new(&paths.frontend_dir).append_index_html_on_directories(true))
        .layer(CorsLayer::permissive());

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3000);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    println!("====================================================");
    println!("  EduSec & Thinky Backend (Rust / Axum)");
    println!("  Local:   http://localhost:{}", port);
    if let Ok(ip) = local_ip_address::local_ip() {
        println!("  LAN:     http://{}:{}", ip, port);
    }
    println!("  Data:    {:?}", paths.data_dir);
    println!("  Books:   {:?}", paths.books_dir);
    println!("  Web UI:  {:?}", paths.frontend_dir);
    println!("====================================================");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("No se pudo enlazar el puerto");
    axum::serve(listener, app)
        .await
        .expect("Error ejecutando el servidor");
}

// ===== REST Handlers =====

async fn health_handler() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok" }))
}

async fn server_info_handler() -> impl IntoResponse {
    let lan_ip = local_ip_address::local_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| "localhost".to_string());
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3000);
    Json(serde_json::json!({
        "lan_ip": lan_ip,
        "port": port
    }))
}

async fn get_topics_handler(State(state): State<Arc<AppState>>) -> Response {
    match load_topics_catalog(&state.paths) {
        Ok(catalog) => Json(catalog).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": err })),
        )
            .into_response(),
    }
}

async fn get_topic_md_handler(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match load_topic_markdown(&state.paths, &id) {
        Ok(md) => (
            StatusCode::OK,
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/markdown; charset=utf-8"),
            )],
            md,
        )
            .into_response(),
        Err(err) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": err })),
        )
            .into_response(),
    }
}

async fn get_topic_quiz_handler(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match load_topic_quiz(&state.paths, &id) {
        Ok(quiz) => {
            let public_questions: Vec<PublicQuestion> =
                quiz.questions.iter().map(PublicQuestion::from).collect();
            let resp = PublicQuizResponse {
                metadata: quiz.metadata,
                total_questions: public_questions.len(),
                questions: public_questions,
            };
            Json(resp).into_response()
        }
        Err(err) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": err })),
        )
            .into_response(),
    }
}

async fn grade_topic_quiz_handler(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<GradeSubmission>,
) -> Response {
    let quiz = match load_topic_quiz(&state.paths, &id) {
        Ok(q) => q,
        Err(err) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": err })),
            )
                .into_response();
        }
    };

    let total = quiz.questions.len();
    let mut correct = 0usize;
    for q in &quiz.questions {
        if let Some(given) = payload.answers.get(&q.id) {
            if given == &q.correct_answer {
                correct += 1;
            }
        }
    }

    let percentage = if total > 0 {
        (correct as f64 / total as f64) * 100.0
    } else {
        0.0
    };
    let score_20 = if total > 0 {
        ((correct as f64 / total as f64) * 20.0).round() as u32
    } else {
        0
    };

    // Intentionally NEVER returns correct answers or per-question breakdown
    let res = GradeResult {
        topic_id: quiz.metadata.id,
        score_20,
        score_formatted: format!("{:02}", score_20),
        correct_count: correct,
        total_questions: total,
        percentage: (percentage * 10.0).round() / 10.0,
    };

    Json(res).into_response()
}

async fn download_topic_pdf_handler(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let Some(parsed) = parse_topic_id(&id) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "ID de tema inválido" })),
        )
            .into_response();
    };

    let pdf_path = resolve_topic_file(&state.paths.data_dir, &parsed, "pdf");
    match tokio::fs::read(&pdf_path).await {
        Ok(bytes) => {
            let disp = format!("attachment; filename=\"{}.pdf\"", parsed.id);
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "application/pdf".to_string()),
                    (header::CONTENT_DISPOSITION, disp),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("PDF no encontrado para {}", parsed.id) })),
        )
            .into_response(),
    }
}

async fn download_book_pdf_handler(
    State(state): State<Arc<AppState>>,
    AxumPath(grade): AxumPath<u8>,
) -> Response {
    if !(1..=5).contains(&grade) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Grado inválido (debe ser 1 a 5)" })),
        )
            .into_response();
    }

    let book_path = resolve_book_file(&state.paths.books_dir, grade);
    match tokio::fs::read(&book_path).await {
        Ok(bytes) => {
            let disp = format!("attachment; filename=\"Matematicas_G{}.pdf\"", grade);
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "application/pdf".to_string()),
                    (header::CONTENT_DISPOSITION, disp),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("Libro no encontrado para grado {}", grade) })),
        )
            .into_response(),
    }
}

// ===== Thinky Party REST =====

async fn create_room_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateRoomRequest>,
) -> Response {
    let quiz = match load_topic_quiz(&state.paths, &req.topic_id) {
        Ok(q) => q,
        Err(err) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": err })),
            )
                .into_response();
        }
    };

    if quiz.questions.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "El cuestionario no tiene preguntas." })),
        )
            .into_response();
    }

    let topic_id = quiz.metadata.id.clone();
    let topic_title = quiz.metadata.title.clone();
    let total_questions = quiz.questions.len();

    let (code, host_token, _room) = state.rooms.create_room(quiz).await;

    Json(CreateRoomResponse {
        code,
        host_token,
        topic_id,
        topic_title,
        total_questions,
        idle_timeout_seconds: IDLE_TIMEOUT_SECONDS,
    })
    .into_response()
}

async fn validate_room_handler(
    State(state): State<Arc<AppState>>,
    AxumPath(code): AxumPath<String>,
) -> Response {
    let clean_code = code.trim().to_string();
    let Some(room_arc) = state.rooms.get_room(&clean_code).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(ValidateRoomResponse {
                valid: false,
                code: clean_code,
                topic_id: None,
                topic_title: None,
                phase: None,
                player_count: 0,
                message: Some("Código inválido. No existe una sala activa con ese número.".into()),
            }),
        )
            .into_response();
    };

    let room = room_arc.read().await;
    if room.phase == RoomPhase::Closed {
        return (
            StatusCode::NOT_FOUND,
            Json(ValidateRoomResponse {
                valid: false,
                code: clean_code,
                topic_id: None,
                topic_title: None,
                phase: None,
                player_count: 0,
                message: Some("Esta sala ya fue cerrada.".into()),
            }),
        )
            .into_response();
    }

    let connected_count = room.players.values().filter(|p| p.connected).count();
    Json(ValidateRoomResponse {
        valid: true,
        code: room.code.clone(),
        topic_id: Some(room.quiz.metadata.id.clone()),
        topic_title: Some(room.quiz.metadata.title.clone()),
        phase: Some(room.phase.as_str().to_string()),
        player_count: connected_count,
        message: None,
    })
    .into_response()
}

async fn export_room_excel_handler(
    State(state): State<Arc<AppState>>,
    AxumPath(code): AxumPath<String>,
) -> Response {
    let Some(room_arc) = state.rooms.get_room(code.trim()).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Sala no encontrada" })),
        )
            .into_response();
    };

    let room = room_arc.read().await;
    match generate_podium_excel(&room) {
        Ok(bytes) => {
            let filename = format!("Thinky_Podio_{}_{}.xlsx", room.quiz.metadata.id, room.code);
            let disp = format!("attachment; filename=\"{}\"", filename);
            (
                StatusCode::OK,
                [
                    (
                        header::CONTENT_TYPE,
                        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                            .to_string(),
                    ),
                    (header::CONTENT_DISPOSITION, disp),
                ],
                bytes,
            )
                .into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Error generando Excel: {}", err) })),
        )
            .into_response(),
    }
}

// ===== WebSockets =====

#[derive(Debug, Deserialize)]
struct HostWsQuery {
    token: String,
}

async fn ws_host_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    AxumPath(code): AxumPath<String>,
    Query(query): Query<HostWsQuery>,
) -> Response {
    let Some(room_arc) = state.rooms.get_room(code.trim()).await else {
        return (StatusCode::NOT_FOUND, "Sala no encontrada").into_response();
    };

    {
        let room = room_arc.read().await;
        if room.host_token != query.token {
            return (StatusCode::UNAUTHORIZED, "Token de profesor inválido").into_response();
        }
    }

    ws.on_upgrade(move |socket| handle_host_socket(socket, state, code))
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum HostClientMessage {
    StartGame,
    Pause,
    Resume,
    NextQuestion,
    SkipPodium,
    CloseRoom,
}

async fn handle_host_socket(socket: WebSocket, state: Arc<AppState>, code: String) {
    let (mut ws_sender, mut ws_receiver) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();

    let Some(room_arc) = state.rooms.get_room(&code).await else {
        return;
    };

    {
        let mut room = room_arc.write().await;
        room.host_tx = Some(tx.clone());
        // Send initial state snapshot to host
        let init_msg = serde_json::json!({
            "type": "host_connected",
            "code": room.code,
            "phase": room.phase.as_str(),
            "paused": room.paused,
            "topic_id": room.quiz.metadata.id,
            "topic_title": room.quiz.metadata.title,
            "total_questions": room.quiz.questions.len(),
            "players": list_players(&room),
            "player_count": room.players.values().filter(|p| p.connected).count(),
            "idle_remaining_seconds": IDLE_TIMEOUT_SECONDS.saturating_sub(room.created_at.elapsed().as_secs()),
            "ever_had_player": room.ever_had_player,
        })
        .to_string();
        let _ = tx.send(init_msg);
    }

    let send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if ws_sender.send(Message::Text(msg)).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = ws_receiver.next().await {
        if let Message::Text(text) = msg {
            if let Ok(cmd) = serde_json::from_str::<HostClientMessage>(&text) {
                let Some(room_arc) = state.rooms.get_room(&code).await else {
                    break;
                };
                match cmd {
                    HostClientMessage::StartGame => {
                        let mut room = room_arc.write().await;
                        let connected_count = room.players.values().filter(|p| p.connected).count();
                        if room.phase == RoomPhase::Lobby {
                            if connected_count < 1 {
                                if let Some(tx) = &room.host_tx {
                                    let _ = tx.send(
                                        serde_json::json!({
                                            "type": "error",
                                            "message": "Se necesita al menos 1 participante para iniciar la partida."
                                        })
                                        .to_string(),
                                    );
                                }
                            } else {
                                start_question(&mut room, 0, &state.rooms);
                            }
                        }
                    }
                    HostClientMessage::Pause => {
                        let mut room = room_arc.write().await;
                        if !room.paused
                            && matches!(
                                room.phase,
                                RoomPhase::Question | RoomPhase::Reveal | RoomPhase::Podium
                            )
                        {
                            let rem = compute_remaining_ms(&room);
                            room.remaining_ms_when_paused = Some(rem);
                            room.paused = true;
                            room.timer_version += 1;
                            broadcast_pause_state(&room);
                        }
                    }
                    HostClientMessage::Resume => {
                        let mut room = room_arc.write().await;
                        if room.paused
                            && matches!(
                                room.phase,
                                RoomPhase::Question | RoomPhase::Reveal | RoomPhase::Podium
                            )
                        {
                            let rem = room.remaining_ms_when_paused.unwrap_or(1000).max(200);
                            room.paused = false;
                            room.phase_duration_ms = rem;
                            room.phase_started_at = Some(Instant::now());
                            room.remaining_ms_when_paused = None;
                            room.timer_version += 1;
                            broadcast_pause_state(&room);
                            state.rooms.schedule_phase_timer(
                                room.code.clone(),
                                room.timer_version,
                                rem,
                            );
                        }
                    }
                    HostClientMessage::NextQuestion => {
                        let mut room = room_arc.write().await;
                        match room.phase {
                            RoomPhase::Question => {
                                enter_reveal(&mut room, &state.rooms);
                            }
                            RoomPhase::Reveal => {
                                if room.current_question_index + 1 >= room.quiz.questions.len() {
                                    enter_final_podium(&mut room);
                                } else {
                                    enter_podium(&mut room, &state.rooms);
                                }
                            }
                            RoomPhase::Podium => {
                                let next_idx = room.current_question_index + 1;
                                start_question(&mut room, next_idx, &state.rooms);
                            }
                            _ => {}
                        }
                    }
                    HostClientMessage::SkipPodium => {
                        let mut room = room_arc.write().await;
                        if matches!(room.phase, RoomPhase::Podium | RoomPhase::Reveal) {
                            let next_idx = room.current_question_index + 1;
                            if next_idx < room.quiz.questions.len() {
                                start_question(&mut room, next_idx, &state.rooms);
                            } else {
                                enter_final_podium(&mut room);
                            }
                        }
                    }
                    HostClientMessage::CloseRoom => {
                        state
                            .rooms
                            .close_room(&code, "El profesor cerró la sala.")
                            .await;
                        break;
                    }
                }
            }
        } else if let Message::Close(_) = msg {
            break;
        }
    }

    drop(tx);
    let _ = tokio::time::timeout(std::time::Duration::from_millis(300), send_task).await;
}

async fn ws_player_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    AxumPath(code): AxumPath<String>,
) -> Response {
    if state.rooms.get_room(code.trim()).await.is_none() {
        return (StatusCode::NOT_FOUND, "Código de sala inválido").into_response();
    }
    ws.on_upgrade(move |socket| handle_player_socket(socket, state, code))
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum PlayerClientMessage {
    Join { name: String },
    Answer { option_id: String },
}

async fn handle_player_socket(socket: WebSocket, state: Arc<AppState>, code: String) {
    let (mut ws_sender, mut ws_receiver) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();

    let send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if ws_sender.send(Message::Text(msg)).await.is_err() {
                break;
            }
        }
    });

    let mut player_id_opt: Option<String> = None;

    while let Some(Ok(msg)) = ws_receiver.next().await {
        if let Message::Text(text) = msg {
            if let Ok(cmd) = serde_json::from_str::<PlayerClientMessage>(&text) {
                let Some(room_arc) = state.rooms.get_room(&code).await else {
                    let _ = tx.send(
                        serde_json::json!({
                            "type": "room_closed",
                            "reason": "La sala ya no está activa."
                        })
                        .to_string(),
                    );
                    break;
                };

                match cmd {
                    PlayerClientMessage::Join { name } => {
                        let clean_name = name.trim().chars().take(28).collect::<String>();
                        if clean_name.is_empty() {
                            let _ = tx.send(
                                serde_json::json!({
                                    "type": "error",
                                    "message": "Por favor ingresa tu nombre."
                                })
                                .to_string(),
                            );
                            continue;
                        }

                        let mut room = room_arc.write().await;
                        if room.phase == RoomPhase::Closed {
                            let _ = tx.send(
                                serde_json::json!({
                                    "type": "room_closed",
                                    "reason": "La sala fue cerrada."
                                })
                                .to_string(),
                            );
                            break;
                        }

                        // Check duplicate name (case-insensitive) and disambiguate if needed
                        let mut final_name = clean_name.clone();
                        let mut suffix = 2u32;
                        while room
                            .players
                            .values()
                            .any(|p| p.name.eq_ignore_ascii_case(&final_name))
                        {
                            final_name = format!("{} ({})", clean_name, suffix);
                            suffix += 1;
                        }

                        let pid = Uuid::new_v4().to_string();
                        room.players.insert(
                            pid.clone(),
                            Player {
                                id: pid.clone(),
                                name: final_name.clone(),
                                score: 0,
                                correct_count: 0,
                                last_points: 0,
                                streak: 0,
                                connected: true,
                                tx: Some(tx.clone()),
                            },
                        );
                        room.ever_had_player = true;
                        player_id_opt = Some(pid.clone());

                        // Send joined confirmation
                        let _ = tx.send(
                            serde_json::json!({
                                "type": "joined",
                                "player_id": pid,
                                "name": final_name,
                                "code": room.code,
                                "topic_id": room.quiz.metadata.id,
                                "topic_title": room.quiz.metadata.title,
                                "phase": room.phase.as_str(),
                                "paused": room.paused,
                            })
                            .to_string(),
                        );

                        // If joining mid-game, sync current phase immediately
                        match room.phase {
                            RoomPhase::Lobby => {
                                broadcast_lobby_update(&room);
                            }
                            RoomPhase::Question => {
                                if let Some(q) = room.quiz.questions.get(room.current_question_index)
                                {
                                    let rem = compute_remaining_ms(&room);
                                    let _ = tx.send(
                                        serde_json::json!({
                                            "type": "question",
                                            "question_index": room.current_question_index,
                                            "total_questions": room.quiz.questions.len(),
                                            "duration_ms": room.question_total_ms,
                                            "remaining_ms": rem,
                                            "paused": room.paused,
                                            "question": PublicQuestion::from(q),
                                        })
                                        .to_string(),
                                    );
                                }
                                broadcast_answer_progress(&room);
                            }
                            RoomPhase::FinalPodium => {
                                let full = build_leaderboard(&room);
                                let top5: Vec<_> = full.iter().take(5).cloned().collect();
                                let _ = tx.send(
                                    serde_json::json!({
                                        "type": "final_podium",
                                        "topic_id": room.quiz.metadata.id,
                                        "topic_title": room.quiz.metadata.title,
                                        "total_questions": room.quiz.questions.len(),
                                        "top5": top5,
                                        "full_podium": full,
                                    })
                                    .to_string(),
                                );
                            }
                            _ => {}
                        }
                    }
                    PlayerClientMessage::Answer { option_id } => {
                        let Some(pid) = &player_id_opt else {
                            continue;
                        };
                        let mut room = room_arc.write().await;
                        if room.phase != RoomPhase::Question || room.paused {
                            continue;
                        }
                        if room.current_answers.contains_key(pid) {
                            continue; // Already answered
                        }

                        let rem = compute_remaining_ms(&room);
                        let elapsed_ms = room.question_total_ms.saturating_sub(rem);
                        room.answer_seq += 1;
                        let seq = room.answer_seq;

                        room.current_answers.insert(
                            pid.clone(),
                            SubmittedAnswer {
                                option_id: option_id.clone(),
                                elapsed_ms,
                                seq,
                            },
                        );

                        let _ = tx.send(
                            serde_json::json!({
                                "type": "answer_received",
                                "option_id": option_id,
                            })
                            .to_string(),
                        );

                        broadcast_answer_progress(&room);

                        // If ALL connected participants have answered, immediately advance to Reveal!
                        let all_answered = room
                            .players
                            .iter()
                            .filter(|(_, p)| p.connected)
                            .all(|(id, _)| room.current_answers.contains_key(id));
                        let connected_count =
                            room.players.values().filter(|p| p.connected).count();

                        if connected_count > 0 && all_answered {
                            enter_reveal(&mut room, &state.rooms);
                        }
                    }
                }
            }
        } else if let Message::Close(_) = msg {
            break;
        }
    }

    // Mark player disconnected on socket close
    if let Some(pid) = player_id_opt {
        if let Some(room_arc) = state.rooms.get_room(&code).await {
            let mut room = room_arc.write().await;
            if let Some(player) = room.players.get_mut(&pid) {
                player.connected = false;
                player.tx = None;
            }
            if room.phase == RoomPhase::Lobby {
                broadcast_lobby_update(&room);
            } else if room.phase == RoomPhase::Question && !room.paused {
                broadcast_answer_progress(&room);
                let connected_count = room.players.values().filter(|p| p.connected).count();
                let all_answered = room
                    .players
                    .iter()
                    .filter(|(_, p)| p.connected)
                    .all(|(id, _)| room.current_answers.contains_key(id));
                if connected_count > 0 && all_answered {
                    enter_reveal(&mut room, &state.rooms);
                }
            }
        }
    }

    drop(tx);
    let _ = tokio::time::timeout(std::time::Duration::from_millis(300), send_task).await;
}
