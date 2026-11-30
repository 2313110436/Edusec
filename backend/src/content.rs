use crate::models::{QuizFile, TopicsCatalog};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ContentPaths {
    pub data_dir: PathBuf,
    pub books_dir: PathBuf,
    pub frontend_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ParsedTopicId {
    pub id: String,
    pub grade: u8,
    #[allow(dead_code)]
    pub topic_number: u32,
}

/// Strictly validates and parses a topic ID like "G1T5" (case-insensitive input normalized to uppercase).
pub fn parse_topic_id(raw: &str) -> Option<ParsedTopicId> {
    let s = raw.trim().to_ascii_uppercase();
    if !s.starts_with('G') {
        return None;
    }
    let rest = &s[1..];
    let t_pos = rest.find('T')?;
    let grade_str = &rest[..t_pos];
    let topic_str = &rest[t_pos + 1..];

    if grade_str.is_empty() || topic_str.is_empty() {
        return None;
    }
    if !grade_str.chars().all(|c| c.is_ascii_digit())
        || !topic_str.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }

    let grade: u8 = grade_str.parse().ok()?;
    let topic_number: u32 = topic_str.parse().ok()?;

    if !(1..=5).contains(&grade) || topic_number == 0 || topic_number > 999 {
        return None;
    }

    Some(ParsedTopicId {
        id: format!("G{}T{}", grade, topic_number),
        grade,
        topic_number,
    })
}

/// Resolves the topic folder supporting both `Grade{n}` and `grade{n}` for cross-platform (Windows & Linux/Render) compatibility.
pub fn resolve_topic_dir(data_dir: &Path, parsed: &ParsedTopicId) -> PathBuf {
    let upper = data_dir
        .join(format!("Grade{}", parsed.grade))
        .join(&parsed.id);
    if upper.exists() {
        return upper;
    }
    let lower = data_dir
        .join(format!("grade{}", parsed.grade))
        .join(&parsed.id);
    if lower.exists() {
        return lower;
    }
    upper
}

pub fn resolve_topic_file(data_dir: &Path, parsed: &ParsedTopicId, ext: &str) -> PathBuf {
    resolve_topic_dir(data_dir, parsed).join(format!("{}.{}", parsed.id, ext))
}

pub fn resolve_book_file(books_dir: &Path, grade: u8) -> PathBuf {
    books_dir.join(format!("Matematicas_G{}.pdf", grade))
}

pub fn load_topics_catalog(paths: &ContentPaths) -> Result<TopicsCatalog, String> {
    let catalog_path = paths.data_dir.join("topics.json");
    let raw = std::fs::read_to_string(&catalog_path)
        .map_err(|e| format!("No se pudo leer topics.json: {}", e))?;
    let mut catalog: TopicsCatalog = serde_json::from_str(&raw)
        .map_err(|e| format!("Error parseando topics.json: {}", e))?;

    for grade_entry in &mut catalog.grades {
        let has_book = resolve_book_file(&paths.books_dir, grade_entry.grade).exists();
        for topic in &mut grade_entry.topics {
            if let Some(parsed) = parse_topic_id(&topic.id) {
                topic.has_md = resolve_topic_file(&paths.data_dir, &parsed, "md").exists();
                topic.has_json = resolve_topic_file(&paths.data_dir, &parsed, "json").exists();
                topic.has_pdf = resolve_topic_file(&paths.data_dir, &parsed, "pdf").exists();
                topic.has_book = has_book;
            }
        }
    }

    Ok(catalog)
}

pub fn load_topic_markdown(paths: &ContentPaths, topic_id: &str) -> Result<String, String> {
    let parsed = parse_topic_id(topic_id).ok_or_else(|| "ID de tema inválido".to_string())?;
    let md_path = resolve_topic_file(&paths.data_dir, &parsed, "md");
    std::fs::read_to_string(&md_path)
        .map_err(|_| format!("Material Markdown no disponible aún para {}", parsed.id))
}

pub fn load_topic_quiz(paths: &ContentPaths, topic_id: &str) -> Result<QuizFile, String> {
    let parsed = parse_topic_id(topic_id).ok_or_else(|| "ID de tema inválido".to_string())?;
    let json_path = resolve_topic_file(&paths.data_dir, &parsed, "json");
    let raw = std::fs::read_to_string(&json_path)
        .map_err(|_| format!("Cuestionario Thinky no disponible aún para {}", parsed.id))?;
    serde_json::from_str(&raw)
        .map_err(|e| format!("Error en el formato JSON de {}: {}", parsed.id, e))
}
