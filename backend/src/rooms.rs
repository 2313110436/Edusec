use crate::models::{LeaderboardEntry, PlayerInfo, PublicQuestion, QuizFile};
use rand::Rng;
use rust_xlsxwriter::{Color, Format, FormatAlign, Workbook};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, RwLock};
use uuid::Uuid;

pub const IDLE_TIMEOUT_SECONDS: u64 = 300; // 5 minutes
pub const REVEAL_DURATION_MS: u64 = 3000; // 3 seconds
pub const PODIUM_DURATION_MS: u64 = 5000; // 5 seconds

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomPhase {
    Lobby,
    Question,
    Reveal,
    Podium,
    FinalPodium,
    Closed,
}

impl RoomPhase {
    pub fn as_str(&self) -> &'static str {
        match self {
            RoomPhase::Lobby => "lobby",
            RoomPhase::Question => "question",
            RoomPhase::Reveal => "reveal",
            RoomPhase::Podium => "podium",
            RoomPhase::FinalPodium => "final_podium",
            RoomPhase::Closed => "closed",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SubmittedAnswer {
    pub option_id: String,
    pub elapsed_ms: u64,
    pub seq: u64,
}

#[derive(Debug)]
pub struct Player {
    pub id: String,
    pub name: String,
    pub score: u32,
    pub correct_count: usize,
    pub last_points: u32,
    pub streak: u32,
    pub connected: bool,
    pub tx: Option<mpsc::UnboundedSender<String>>,
}

pub struct Room {
    pub code: String,
    pub host_token: String,
    pub quiz: QuizFile,
    pub phase: RoomPhase,
    pub paused: bool,
    pub current_question_index: usize,
    pub question_total_ms: u64,
    pub phase_duration_ms: u64,
    pub phase_started_at: Option<Instant>,
    pub remaining_ms_when_paused: Option<u64>,
    pub timer_version: u64,
    pub ever_had_player: bool,
    pub created_at: Instant,
    pub players: HashMap<String, Player>,
    pub current_answers: HashMap<String, SubmittedAnswer>,
    pub answer_seq: u64,
    pub host_tx: Option<mpsc::UnboundedSender<String>>,
}

pub type SharedRoom = Arc<RwLock<Room>>;

#[derive(Clone, Default)]
pub struct RoomManager {
    pub rooms: Arc<RwLock<HashMap<String, SharedRoom>>>,
}

impl RoomManager {
    pub fn new() -> Self {
        Self {
            rooms: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn create_room(&self, quiz: QuizFile) -> (String, String, SharedRoom) {
        let mut rooms_guard = self.rooms.write().await;

        // Generate unique 4-digit numeric code (1000..=9999)
        let mut rng = rand::thread_rng();
        let code = loop {
            let candidate = format!("{:04}", rng.gen_range(1000..=9999));
            if !rooms_guard.contains_key(&candidate) {
                break candidate;
            }
        };

        let host_token = Uuid::new_v4().to_string();
        let room = Room {
            code: code.clone(),
            host_token: host_token.clone(),
            quiz,
            phase: RoomPhase::Lobby,
            paused: false,
            current_question_index: 0,
            question_total_ms: 30_000,
            phase_duration_ms: 0,
            phase_started_at: None,
            remaining_ms_when_paused: None,
            timer_version: 0,
            ever_had_player: false,
            created_at: Instant::now(),
            players: HashMap::new(),
            current_answers: HashMap::new(),
            answer_seq: 0,
            host_tx: None,
        };

        let shared = Arc::new(RwLock::new(room));
        rooms_guard.insert(code.clone(), shared.clone());
        drop(rooms_guard);

        // Spawn 5-minute idle auto-close watchdog
        let manager_clone = self.clone();
        let code_clone = code.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(IDLE_TIMEOUT_SECONDS)).await;
            if let Some(room_arc) = manager_clone.get_room(&code_clone).await {
                let should_close = {
                    let room = room_arc.read().await;
                    room.phase == RoomPhase::Lobby && !room.ever_had_player
                };
                if should_close {
                    manager_clone
                        .close_room(
                            &code_clone,
                            "La sala se cerró automáticamente tras 5 minutos sin participantes.",
                        )
                        .await;
                }
            }
        });

        (code, host_token, shared)
    }

    pub async fn get_room(&self, code: &str) -> Option<SharedRoom> {
        let rooms = self.rooms.read().await;
        rooms.get(code).cloned()
    }

    pub async fn close_room(&self, code: &str, reason: &str) {
        let room_opt = {
            let mut rooms = self.rooms.write().await;
            rooms.remove(code)
        };

        if let Some(room_arc) = room_opt {
            let mut room = room_arc.write().await;
            room.phase = RoomPhase::Closed;
            room.timer_version += 1;

            let msg = serde_json::json!({
                "type": "room_closed",
                "reason": reason
            })
            .to_string();

            if let Some(tx) = &room.host_tx {
                let _ = tx.send(msg.clone());
            }
            for player in room.players.values() {
                if let Some(tx) = &player.tx {
                    let _ = tx.send(msg.clone());
                }
            }
            room.host_tx = None;
            for player in room.players.values_mut() {
                player.tx = None;
                player.connected = false;
            }
        }
    }

    pub fn schedule_phase_timer(&self, code: String, expected_version: u64, duration_ms: u64) {
        let manager = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(duration_ms)).await;
            let Some(room_arc) = manager.get_room(&code).await else {
                return;
            };

            let mut room = room_arc.write().await;
            if room.timer_version != expected_version
                || room.paused
                || room.phase == RoomPhase::Closed
            {
                return;
            }

            match room.phase {
                RoomPhase::Question => {
                    enter_reveal(&mut room, &manager);
                }
                RoomPhase::Reveal => {
                    if room.current_question_index + 1 >= room.quiz.questions.len() {
                        enter_final_podium(&mut room);
                    } else {
                        enter_podium(&mut room, &manager);
                    }
                }
                RoomPhase::Podium => {
                    let next_idx = room.current_question_index + 1;
                    if next_idx < room.quiz.questions.len() {
                        start_question(&mut room, next_idx, &manager);
                    } else {
                        enter_final_podium(&mut room);
                    }
                }
                _ => {}
            }
        });
    }
}

// ===== State Transitions =====

pub fn compute_remaining_ms(room: &Room) -> u64 {
    if room.paused {
        return room.remaining_ms_when_paused.unwrap_or(0);
    }
    if let Some(started) = room.phase_started_at {
        let elapsed = started.elapsed().as_millis() as u64;
        room.phase_duration_ms.saturating_sub(elapsed)
    } else {
        0
    }
}

pub fn build_leaderboard(room: &Room) -> Vec<LeaderboardEntry> {
    let total_q = room.quiz.questions.len();
    let mut entries: Vec<LeaderboardEntry> = room
        .players
        .values()
        .map(|p| LeaderboardEntry {
            rank: 0,
            player_id: p.id.clone(),
            name: p.name.clone(),
            score: p.score,
            correct_count: p.correct_count,
            total_questions: total_q,
            last_points: p.last_points,
            streak: p.streak,
        })
        .collect();

    entries.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.correct_count.cmp(&a.correct_count))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    for (idx, entry) in entries.iter_mut().enumerate() {
        entry.rank = idx + 1;
    }

    entries
}

pub fn list_players(room: &Room) -> Vec<PlayerInfo> {
    let mut list: Vec<PlayerInfo> = room
        .players
        .values()
        .map(|p| PlayerInfo {
            id: p.id.clone(),
            name: p.name.clone(),
            connected: p.connected,
        })
        .collect();
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

pub fn broadcast_lobby_update(room: &Room) {
    let players = list_players(room);
    let connected_count = players.iter().filter(|p| p.connected).count();
    let idle_remaining = IDLE_TIMEOUT_SECONDS
        .saturating_sub(room.created_at.elapsed().as_secs());

    let msg = serde_json::json!({
        "type": "lobby_update",
        "code": room.code,
        "topic_id": room.quiz.metadata.id,
        "topic_title": room.quiz.metadata.title,
        "total_questions": room.quiz.questions.len(),
        "players": players,
        "player_count": connected_count,
        "ever_had_player": room.ever_had_player,
        "idle_remaining_seconds": idle_remaining,
    })
    .to_string();

    send_to_all(room, &msg);
}

pub fn broadcast_pause_state(room: &Room) {
    let rem = compute_remaining_ms(room);
    let msg = serde_json::json!({
        "type": "pause_state",
        "paused": room.paused,
        "phase": room.phase.as_str(),
        "remaining_ms": rem,
        "duration_ms": room.phase_duration_ms,
    })
    .to_string();

    send_to_all(room, &msg);
}

pub fn broadcast_answer_progress(room: &Room) {
    let answered_count = room.current_answers.len();
    let connected_count = room.players.values().filter(|p| p.connected).count();
    let msg = serde_json::json!({
        "type": "answer_progress",
        "answered_count": answered_count,
        "total_players": connected_count,
    })
    .to_string();

    if let Some(tx) = &room.host_tx {
        let _ = tx.send(msg);
    }
}

pub fn start_question(room: &mut Room, index: usize, manager: &RoomManager) {
    if index >= room.quiz.questions.len() {
        enter_final_podium(room);
        return;
    }

    let q = &room.quiz.questions[index];
    let time_sec = if q.time_limit_seconds > 0 {
        q.time_limit_seconds
    } else {
        room.quiz.settings.party.question_time_seconds.max(10)
    };
    let duration_ms = time_sec * 1000;

    room.phase = RoomPhase::Question;
    room.paused = false;
    room.current_question_index = index;
    room.question_total_ms = duration_ms;
    room.phase_duration_ms = duration_ms;
    room.phase_started_at = Some(Instant::now());
    room.remaining_ms_when_paused = None;
    room.current_answers.clear();
    room.answer_seq = 0;
    room.timer_version += 1;

    let public_q = PublicQuestion::from(q);
    let total_questions = room.quiz.questions.len();
    let connected_count = room.players.values().filter(|p| p.connected).count();

    let msg = serde_json::json!({
        "type": "question",
        "question_index": index,
        "total_questions": total_questions,
        "duration_ms": duration_ms,
        "remaining_ms": duration_ms,
        "paused": false,
        "total_players": connected_count,
        "question": public_q,
    })
    .to_string();

    send_to_all(room, &msg);
    manager.schedule_phase_timer(room.code.clone(), room.timer_version, duration_ms);
}

pub fn enter_reveal(room: &mut Room, manager: &RoomManager) {
    if room.phase == RoomPhase::Closed || room.current_question_index >= room.quiz.questions.len() {
        return;
    }

    let q = room.quiz.questions[room.current_question_index].clone();
    let total_ms = room.question_total_ms.max(1000);

    // Count option selections for host display
    let mut option_counts: HashMap<String, usize> = HashMap::new();
    for opt in &q.options {
        option_counts.insert(opt.id.clone(), 0);
    }
    for ans in room.current_answers.values() {
        *option_counts.entry(ans.option_id.clone()).or_insert(0) += 1;
    }

    // Score correct players considering: correctness, response time, and who answered first
    let mut correct_submissions: Vec<(String, u64, u64)> = room
        .current_answers
        .iter()
        .filter(|(_, ans)| ans.option_id == q.correct_answer)
        .map(|(pid, ans)| (pid.clone(), ans.elapsed_ms, ans.seq))
        .collect();

    correct_submissions.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2)));

    let mut earned_map: HashMap<String, u32> = HashMap::new();
    let base_points = q.points.max(500);

    for (order_idx, (pid, elapsed_ms, _seq)) in correct_submissions.iter().enumerate() {
        let clamped_elapsed = (*elapsed_ms).min(total_ms);
        let time_ratio = ((total_ms - clamped_elapsed) as f64 / total_ms as f64).clamp(0.0, 1.0);
        // 50% base + 50% speed bonus
        let speed_points = (base_points as f64 * (0.5 + 0.5 * time_ratio)).round() as u32;
        // Order-of-response bonus for answering first
        let first_bonus: u32 = match order_idx {
            0 => 100,
            1 => 60,
            2 => 30,
            3 => 15,
            _ => 0,
        };
        earned_map.insert(pid.clone(), speed_points + first_bonus);
    }

    for (pid, player) in room.players.iter_mut() {
        if let Some(&pts) = earned_map.get(pid) {
            player.score += pts;
            player.correct_count += 1;
            player.last_points = pts;
            player.streak += 1;
        } else {
            player.last_points = 0;
            player.streak = 0;
        }
    }

    room.phase = RoomPhase::Reveal;
    room.paused = false;
    room.phase_duration_ms = REVEAL_DURATION_MS;
    room.phase_started_at = Some(Instant::now());
    room.remaining_ms_when_paused = None;
    room.timer_version += 1;

    let leaderboard = build_leaderboard(room);
    let rank_map: HashMap<String, usize> = leaderboard
        .iter()
        .map(|e| (e.player_id.clone(), e.rank))
        .collect();

    // Send reveal to host
    let host_msg = serde_json::json!({
        "type": "reveal",
        "question_index": room.current_question_index,
        "total_questions": room.quiz.questions.len(),
        "correct_answer": q.correct_answer,
        "explanation": q.explanation,
        "option_counts": option_counts,
        "duration_ms": REVEAL_DURATION_MS,
        "remaining_ms": REVEAL_DURATION_MS,
        "paused": false,
    })
    .to_string();

    if let Some(tx) = &room.host_tx {
        let _ = tx.send(host_msg);
    }

    // Send personalized reveal to each player
    for (pid, player) in &room.players {
        if let Some(tx) = &player.tx {
            let selected = room.current_answers.get(pid).map(|a| a.option_id.clone());
            let is_correct = selected.as_deref() == Some(q.correct_answer.as_str());
            let player_msg = serde_json::json!({
                "type": "reveal",
                "question_index": room.current_question_index,
                "total_questions": room.quiz.questions.len(),
                "correct_answer": q.correct_answer,
                "selected_answer": selected,
                "is_correct": is_correct,
                "points_earned": player.last_points,
                "total_score": player.score,
                "rank": rank_map.get(pid).copied().unwrap_or(0),
                "streak": player.streak,
                "duration_ms": REVEAL_DURATION_MS,
                "remaining_ms": REVEAL_DURATION_MS,
                "paused": false,
            })
            .to_string();
            let _ = tx.send(player_msg);
        }
    }

    manager.schedule_phase_timer(room.code.clone(), room.timer_version, REVEAL_DURATION_MS);
}

pub fn enter_podium(room: &mut Room, manager: &RoomManager) {
    let podium_ms = PODIUM_DURATION_MS;

    room.phase = RoomPhase::Podium;
    room.paused = false;
    room.phase_duration_ms = podium_ms;
    room.phase_started_at = Some(Instant::now());
    room.remaining_ms_when_paused = None;
    room.timer_version += 1;

    let full = build_leaderboard(room);
    let top5: Vec<LeaderboardEntry> = full.into_iter().take(5).collect();

    let msg = serde_json::json!({
        "type": "podium",
        "question_index": room.current_question_index,
        "total_questions": room.quiz.questions.len(),
        "top5": top5,
        "duration_ms": podium_ms,
        "remaining_ms": podium_ms,
        "paused": false,
    })
    .to_string();

    send_to_all(room, &msg);
    manager.schedule_phase_timer(room.code.clone(), room.timer_version, podium_ms);
}

pub fn enter_final_podium(room: &mut Room) {
    room.phase = RoomPhase::FinalPodium;
    room.paused = false;
    room.phase_duration_ms = 0;
    room.phase_started_at = None;
    room.remaining_ms_when_paused = None;
    room.timer_version += 1;

    let full = build_leaderboard(room);
    let top5: Vec<LeaderboardEntry> = full.iter().take(5).cloned().collect();

    let msg = serde_json::json!({
        "type": "final_podium",
        "topic_id": room.quiz.metadata.id,
        "topic_title": room.quiz.metadata.title,
        "total_questions": room.quiz.questions.len(),
        "top5": top5,
        "full_podium": full,
    })
    .to_string();

    send_to_all(room, &msg);
}

pub fn send_to_all(room: &Room, msg: &str) {
    if let Some(tx) = &room.host_tx {
        let _ = tx.send(msg.to_string());
    }
    for player in room.players.values() {
        if let Some(tx) = &player.tx {
            let _ = tx.send(msg.to_string());
        }
    }
}

/// Generates a styled .xlsx workbook of the complete podium for download.
pub fn generate_podium_excel(room: &Room) -> Result<Vec<u8>, String> {
    let mut workbook = Workbook::new();
    let worksheet = workbook.add_worksheet();
    worksheet
        .set_name("Podio Thinky")
        .map_err(|e| e.to_string())?;

    let title_fmt = Format::new()
        .set_bold()
        .set_font_size(14)
        .set_font_color(Color::RGB(0x2A211B));
    let meta_fmt = Format::new()
        .set_italic()
        .set_font_size(10)
        .set_font_color(Color::RGB(0x5C4D42));
    let header_fmt = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x8C3D25))
        .set_align(FormatAlign::Center);
    let cell_center = Format::new().set_align(FormatAlign::Center);
    let cell_left = Format::new().set_align(FormatAlign::Left);

    worksheet
        .write_string_with_format(
            0,
            0,
            format!("Thinky Party - Resultados: {}", room.quiz.metadata.title),
            &title_fmt,
        )
        .map_err(|e| e.to_string())?;
    worksheet
        .write_string_with_format(
            1,
            0,
            format!(
                "Tema: {} | Código de sala: {} | Total de preguntas: {}",
                room.quiz.metadata.id,
                room.code,
                room.quiz.questions.len()
            ),
            &meta_fmt,
        )
        .map_err(|e| e.to_string())?;

    let headers = [
        "Puesto",
        "Participante",
        "Preguntas Correctas",
        "Total Preguntas",
        "Precisión (%)",
        "Puntaje Total",
    ];
    for (col, h) in headers.iter().enumerate() {
        worksheet
            .write_string_with_format(3, col as u16, *h, &header_fmt)
            .map_err(|e| e.to_string())?;
    }

    let leaderboard = build_leaderboard(room);
    for (idx, entry) in leaderboard.iter().enumerate() {
        let row = (4 + idx) as u32;
        let pct = if entry.total_questions > 0 {
            (entry.correct_count as f64 / entry.total_questions as f64) * 100.0
        } else {
            0.0
        };

        worksheet
            .write_number_with_format(row, 0, entry.rank as f64, &cell_center)
            .map_err(|e| e.to_string())?;
        worksheet
            .write_string_with_format(row, 1, &entry.name, &cell_left)
            .map_err(|e| e.to_string())?;
        worksheet
            .write_number_with_format(row, 2, entry.correct_count as f64, &cell_center)
            .map_err(|e| e.to_string())?;
        worksheet
            .write_number_with_format(row, 3, entry.total_questions as f64, &cell_center)
            .map_err(|e| e.to_string())?;
        worksheet
            .write_string_with_format(row, 4, format!("{:.1}%", pct), &cell_center)
            .map_err(|e| e.to_string())?;
        worksheet
            .write_number_with_format(row, 5, entry.score as f64, &cell_center)
            .map_err(|e| e.to_string())?;
    }

    worksheet.set_column_width(0, 10).ok();
    worksheet.set_column_width(1, 28).ok();
    worksheet.set_column_width(2, 22).ok();
    worksheet.set_column_width(3, 18).ok();
    worksheet.set_column_width(4, 16).ok();
    worksheet.set_column_width(5, 16).ok();

    workbook.save_to_buffer().map_err(|e| e.to_string())
}
