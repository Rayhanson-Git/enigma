//! Transcript notes (36): what was said in a conversation's voice clips, kept as one note beside the chat.

pub const FOLDER: &str = "Claude/Transcripts/";
const SUFFIX: &str = " (transcript).md";

/// chat_of(path) (36 §1.1): the chat a transcript note belongs to; nothing for any other path.
pub fn chat_of(path: &str) -> Option<String> {
    let chat = path.strip_prefix(FOLDER)?.strip_suffix(SUFFIX)?;
    (!chat.is_empty()).then(|| format!("{chat}.md"))
}

/// path_of(chat) (36 §1.1): the transcript note of a chat.
pub fn path_of(chat: &str) -> String {
    format!("{FOLDER}{}{SUFFIX}", chat.strip_suffix(".md").unwrap_or(chat))
}

/// A lane with every transcript standing as its conversation (36 §2.2): the conversation keeps the better place
/// and stands once; a transcript whose chat is no candidate is dropped.
pub fn folded(lane: Vec<String>, candidates: &std::collections::HashSet<&str>) -> Vec<String> {
    if !lane.iter().any(|path| path.starts_with(FOLDER)) {
        return lane;
    }
    let mut seen = std::collections::HashSet::new();
    lane.into_iter()
        .filter_map(|path| match chat_of(&path) {
            Some(chat) => candidates.contains(chat.as_str()).then_some(chat),
            None => Some(path),
        })
        .filter(|path| seen.insert(path.clone()))
        .collect()
}
