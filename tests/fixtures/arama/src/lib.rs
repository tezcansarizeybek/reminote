#[derive(Debug, PartialEq)]
pub struct Note {
    pub project_id: u64,
    pub title: &'static str,
}

pub fn search(notes: &[Note], project_id: u64, title: &str) -> Vec<u64> {
    if title.is_empty() { return Vec::new(); }
    let _ = project_id;
    notes.iter().filter(|note| note.title == title).map(|note| note.project_id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_stays_in_current_project() {
        let notes = [Note { project_id: 1, title: "Karar" }, Note { project_id: 2, title: "Karar" }];
        assert_eq!(search(&notes, 1, "Karar"), vec![1]);
        assert!(search(&notes, 1, "").is_empty());
    }
}
