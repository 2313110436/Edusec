use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ===== Topics Catalog (topics.json) =====

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicsCatalog {
    pub metadata: serde_json::Value,
    pub grades: Vec<GradeEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeEntry {
    pub grade: u8,
    pub title: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub total_topics: usize,
    pub topics: Vec<TopicEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicEntry {
    pub id: String,
    pub number: u32,
    #[serde(default)]
    pub folder: String,
    pub title: String,
    #[serde(default)]
    pub subtopics: Vec<String>,
    // Enriched dynamically by backend
    #[serde(default)]
    pub has_md: bool,
    #[serde(default)]
    pub has_json: bool,
    #[serde(default)]
    pub has_pdf: bool,
    #[serde(default)]
    pub has_book: bool,
}

// ===== Thinky Quiz JSON =====

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuizFile {
    pub metadata: QuizMetadata,
    #[serde(default)]
    pub settings: QuizSettings,
    pub questions: Vec<QuizQuestion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuizMetadata {
    pub id: String,
    pub grade: u8,
    pub topic_number: u32,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub language: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct QuizSettings {
    #[serde(default)]
    pub individual: IndividualSettings,
    #[serde(default)]
    pub party: PartySettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndividualSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub show_correct_answers: bool,
    #[serde(default)]
    pub show_explanations: bool,
    #[serde(default)]
    pub grade_scale: GradeScale,
}

impl Default for IndividualSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            show_correct_answers: false,
            show_explanations: false,
            grade_scale: GradeScale::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeScale {
    #[serde(default)]
    pub min: u32,
    #[serde(default = "default_20")]
    pub max: u32,
    #[serde(default)]
    pub decimals: u32,
}

impl Default for GradeScale {
    fn default() -> Self {
        Self {
            min: 0,
            max: 20,
            decimals: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartySettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_one")]
    pub min_players: usize,
    #[serde(default = "default_40")]
    pub max_players: usize,
    #[serde(default = "default_30")]
    pub question_time_seconds: u64,
    #[serde(default = "default_true")]
    pub show_correct_answer_after_question: bool,
    #[serde(default = "default_true")]
    pub show_podium_after_question: bool,
    #[serde(default = "default_5")]
    pub podium_duration_seconds: u64,
    #[serde(default = "default_true")]
    pub final_podium: bool,
}

impl Default for PartySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            min_players: 1,
            max_players: 40,
            question_time_seconds: 30,
            show_correct_answer_after_question: true,
            show_podium_after_question: true,
            podium_duration_seconds: 5,
            final_podium: true,
        }
    }
}

fn default_true() -> bool { true }
fn default_one() -> usize { 1 }
fn default_5() -> u64 { 5 }
fn default_20() -> u32 { 20 }
fn default_30() -> u64 { 30 }
fn default_40() -> usize { 40 }
fn default_1000() -> u32 { 1000 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuizOption {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuizQuestion {
    pub id: String,
    #[serde(rename = "type")]
    pub question_type: String,
    #[serde(default)]
    pub difficulty: String,
    #[serde(default = "default_1000")]
    pub points: u32,
    #[serde(default = "default_30")]
    pub time_limit_seconds: u64,
    pub question: String,
    pub options: Vec<QuizOption>,
    pub correct_answer: String,
    #[serde(default)]
    pub explanation: String,
}

// Sanitized question sent to individual practice & live party (no correct_answer!)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicQuestion {
    pub id: String,
    #[serde(rename = "type")]
    pub question_type: String,
    pub difficulty: String,
    pub points: u32,
    pub time_limit_seconds: u64,
    pub question: String,
    pub options: Vec<QuizOption>,
}

impl From<&QuizQuestion> for PublicQuestion {
    fn from(q: &QuizQuestion) -> Self {
        Self {
            id: q.id.clone(),
            question_type: q.question_type.clone(),
            difficulty: q.difficulty.clone(),
            points: q.points,
            time_limit_seconds: q.time_limit_seconds,
            question: q.question.clone(),
            options: q.options.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicQuizResponse {
    pub metadata: QuizMetadata,
    pub total_questions: usize,
    pub questions: Vec<PublicQuestion>,
}

// ===== Individual Grading =====

#[derive(Debug, Deserialize)]
pub struct GradeSubmission {
    pub answers: HashMap<String, String>, // question_id -> option_id
}

#[derive(Debug, Serialize)]
pub struct GradeResult {
    pub topic_id: String,
    pub score_20: u32,
    pub score_formatted: String,
    pub correct_count: usize,
    pub total_questions: usize,
    pub percentage: f64,
}

// ===== Room REST DTOs =====

#[derive(Debug, Deserialize)]
pub struct CreateRoomRequest {
    pub topic_id: String,
}

#[derive(Debug, Serialize)]
pub struct CreateRoomResponse {
    pub code: String,
    pub host_token: String,
    pub topic_id: String,
    pub topic_title: String,
    pub total_questions: usize,
    pub idle_timeout_seconds: u64,
}

#[derive(Debug, Serialize)]
pub struct ValidateRoomResponse {
    pub valid: bool,
    pub code: String,
    pub topic_id: Option<String>,
    pub topic_title: Option<String>,
    pub phase: Option<String>,
    pub player_count: usize,
    pub message: Option<String>,
}

// ===== Leaderboard / Podium =====

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderboardEntry {
    pub rank: usize,
    pub player_id: String,
    pub name: String,
    pub score: u32,
    pub correct_count: usize,
    pub total_questions: usize,
    pub last_points: u32,
    pub streak: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerInfo {
    pub id: String,
    pub name: String,
    pub connected: bool,
}
