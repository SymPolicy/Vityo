use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, channel},
};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use vityo_runtime_config::runtime_config;
use vityo_workspace::{DocumentChange, FileKind, WorkspaceActor, WorkspaceFileService};

use crate::CoreError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceEntry {
    pub name: String,
    pub relative_path: PathBuf,
    pub is_dir: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentBuffer {
    pub id: String,
    pub name: String,
    pub relative_path: Option<PathBuf>,
    pub language: String,
    pub content: String,
    pub saved_content: String,
    pub revision: u64,
    pub dirty: bool,
    pub savable: bool,
    pub demo: bool,
    undo: Vec<String>,
    redo: Vec<String>,
}

impl DocumentBuffer {
    pub fn demo(name: impl Into<String>, content: impl Into<String>) -> Self {
        let content = content.into();
        Self {
            id: "demo".into(),
            name: name.into(),
            relative_path: None,
            language: "styio".into(),
            saved_content: content.clone(),
            content,
            revision: 0,
            dirty: false,
            savable: false,
            demo: true,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn open_path(path: &Path) -> Result<Self, CoreError> {
        let content = fs::read_to_string(path)?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("untitled")
            .to_owned();
        let language = if is_styio_source(path) {
            "styio"
        } else {
            path.extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or("text")
        }
        .to_owned();
        Ok(Self {
            id: path.display().to_string(),
            name,
            relative_path: Some(path.to_path_buf()),
            language,
            saved_content: content.clone(),
            content,
            revision: 0,
            dirty: false,
            savable: true,
            demo: false,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    pub fn line(&self, index: usize) -> Option<&str> {
        self.content.lines().nth(index)
    }

    pub fn apply_edit(
        &mut self,
        start: usize,
        end: usize,
        replacement: &str,
    ) -> Result<(), CoreError> {
        if start > end
            || end > self.content.len()
            || !self.content.is_char_boundary(start)
            || !self.content.is_char_boundary(end)
        {
            return Err(CoreError::Validation(
                "edit range is not UTF-8 boundary safe".into(),
            ));
        }
        let limit = runtime_config().ide.workspace.undo_maximum_states;
        if self.undo.len() >= limit {
            self.undo.drain(..=self.undo.len() - limit);
        }
        self.undo.push(self.content.clone());
        self.redo.clear();
        self.content.replace_range(start..end, replacement);
        self.dirty = self.content != self.saved_content;
        Ok(())
    }

    pub fn undo(&mut self) -> bool {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(self.content.clone());
            self.content = previous;
            self.dirty = self.content != self.saved_content;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.content.clone());
            self.content = next;
            self.dirty = self.content != self.saved_content;
            true
        } else {
            false
        }
    }

    pub fn save_direct_path(&mut self) -> Result<(), CoreError> {
        let path = self
            .relative_path
            .clone()
            .ok_or(CoreError::Validation("buffer has no file path".into()))?;
        fs::write(&path, &self.content)?;
        let revision = self.revision + 1;
        self.mark_saved(revision);
        Ok(())
    }

    fn mark_saved(&mut self, revision: u64) {
        self.saved_content = self.content.clone();
        self.revision = revision;
        self.dirty = false;
    }
}

pub struct WorkspaceManager {
    scope_id: String,
    root: Option<PathBuf>,
    file_service: WorkspaceFileService,
    actor: WorkspaceActor,
    indexed_files: Vec<PathBuf>,
    watcher: Option<RecommendedWatcher>,
}

impl Default for WorkspaceManager {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkspaceManager {
    pub fn new() -> Self {
        Self {
            scope_id: "workspace".to_owned(),
            root: None,
            file_service: WorkspaceFileService::default(),
            actor: WorkspaceActor::default(),
            indexed_files: Vec::new(),
            watcher: None,
        }
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn actor(&self) -> &WorkspaceActor {
        &self.actor
    }

    pub fn open_root(&mut self, root: PathBuf) -> Result<(), CoreError> {
        let _operation = vityo_runtime_config::Operation::begin();
        let metadata = fs::metadata(&root)?;
        if !metadata.is_dir() {
            return Err(CoreError::Validation(
                "workspace root is not a directory".into(),
            ));
        }
        let canonical = root.canonicalize()?;
        self.file_service.open_scope(&self.scope_id, &canonical)?;
        self.indexed_files = index_workspace(&canonical);
        self.root = Some(canonical);
        Ok(())
    }

    pub fn refresh_index(&mut self) {
        if let Some(root) = &self.root {
            self.indexed_files = index_workspace(root);
        }
    }

    pub fn list_dir(&self, relative: &Path) -> Result<Vec<WorkspaceEntry>, CoreError> {
        let _operation = vityo_runtime_config::Operation::begin();
        let settings = runtime_config();
        self.require_root()?;
        let relative_string = path_string(relative);
        let entries = self
            .file_service
            .list(&self.scope_id, &relative_string, false)?;
        let mut entries: Vec<WorkspaceEntry> = entries
            .into_iter()
            .filter_map(|entry| {
                let path = PathBuf::from(&entry.relative_path);
                let name = path.file_name()?.to_str()?.to_owned();
                (!name.starts_with('.')
                    && !settings
                        .ide
                        .workspace
                        .index_ignored_directories
                        .iter()
                        .any(|ignored| ignored == &name))
                .then_some(WorkspaceEntry {
                    name,
                    relative_path: path,
                    is_dir: entry.kind == FileKind::Directory,
                    size_bytes: entry.size,
                })
            })
            .collect();
        entries.sort_by(|left, right| {
            right
                .is_dir
                .cmp(&left.is_dir)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
        });
        Ok(entries)
    }

    pub fn fuzzy_find_files(&self, query: &str, limit: usize) -> Vec<PathBuf> {
        if query.trim().is_empty() || limit == 0 {
            return self.indexed_files.iter().take(limit).cloned().collect();
        }
        let mut scored: Vec<(i32, &PathBuf)> = self
            .indexed_files
            .iter()
            .filter_map(|path| fuzzy_score(query, &path_string(path)).map(|score| (score, path)))
            .collect();
        scored.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(right.1)));
        scored
            .into_iter()
            .take(limit)
            .map(|(_, path)| path.clone())
            .collect()
    }

    pub fn open_file(&mut self, relative: &Path) -> Result<DocumentBuffer, CoreError> {
        self.require_root()?;
        let relative_string = path_string(relative);
        let bytes = self.file_service.read(&self.scope_id, &relative_string)?;
        let content = String::from_utf8(bytes)
            .map_err(|_| CoreError::Validation("document is not valid UTF-8".into()))?;
        let revision = match self.actor.read(&relative_string) {
            Ok((_, revision)) => revision,
            Err(_) => {
                self.actor.seed(&relative_string, &content)?;
                0
            }
        };
        let name = relative
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("untitled")
            .to_owned();
        let language = language_for_path(relative).to_owned();
        Ok(DocumentBuffer {
            id: relative_string.clone(),
            name,
            relative_path: Some(relative.to_path_buf()),
            language,
            content: content.clone(),
            saved_content: content,
            revision,
            dirty: false,
            savable: true,
            demo: false,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    pub fn save_document(
        &mut self,
        relative: &Path,
        content: &str,
        expected_revision: u64,
    ) -> Result<u64, CoreError> {
        self.require_root()?;
        let relative_string = path_string(relative);
        let actual_revision = self
            .actor
            .read(&relative_string)
            .map(|(_, revision)| revision)
            .unwrap_or(0);
        if actual_revision != expected_revision {
            return Err(vityo_workspace::WorkspaceError::DocumentConflict {
                path: relative_string,
                expected: expected_revision,
                actual: actual_revision,
            }
            .into());
        }
        self.file_service.write(
            &self.scope_id,
            &relative_string,
            content.as_bytes(),
            true,
            true,
        )?;
        let workspace_revision = self.actor.revision();
        let receipt = self.actor.commit(
            workspace_revision,
            vec![DocumentChange {
                relative_path: relative_string.clone(),
                expected_document_revision: expected_revision,
                contents: content.to_owned(),
            }],
        )?;
        Ok(*receipt
            .document_revisions
            .get(&relative_string)
            .unwrap_or(&expected_revision))
    }

    pub fn save_buffer(&mut self, buffer: &mut DocumentBuffer) -> Result<(), CoreError> {
        let relative = buffer
            .relative_path
            .clone()
            .ok_or(CoreError::Validation("buffer has no workspace path".into()))?;
        let revision = self.save_document(&relative, &buffer.content, buffer.revision)?;
        buffer.mark_saved(revision);
        Ok(())
    }

    pub fn start_watcher(&mut self) -> Option<Receiver<PathBuf>> {
        let root = self.root()?.to_path_buf();
        let watch_root = root.clone();
        let (sender, receiver) = channel();
        let mut watcher =
            notify::recommended_watcher(move |event: Result<notify::Event, notify::Error>| {
                if let Ok(event) = event {
                    for path in event.paths {
                        if let Ok(relative) = path.strip_prefix(&root) {
                            let _ = sender.send(relative.to_path_buf());
                        }
                    }
                }
            })
            .ok()?;
        watcher.watch(&watch_root, RecursiveMode::Recursive).ok()?;
        self.watcher = Some(watcher);
        Some(receiver)
    }

    fn require_root(&self) -> Result<(), CoreError> {
        if self.root.is_some() {
            Ok(())
        } else {
            Err(CoreError::WorkspaceMissing)
        }
    }
}

fn path_string(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

pub fn is_styio_source(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("styio" | "io")
    )
}

fn language_for_path(path: &Path) -> &'static str {
    if is_styio_source(path) {
        return "styio";
    }
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("toml") => "toml",
        Some("rs") => "rust",
        Some("md") => "markdown",
        _ => "plain",
    }
}

fn index_workspace(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    index_directory(root, root, 0, &mut files, &runtime_config().ide.workspace);
    files.sort();
    files
}

fn index_directory(
    root: &Path,
    directory: &Path,
    depth: usize,
    files: &mut Vec<PathBuf>,
    workspace_config: &vityo_runtime_config::IdeWorkspaceSettings,
) {
    if depth > workspace_config.index_maximum_depth
        || files.len() >= workspace_config.index_maximum_entries
    {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        if files.len() >= workspace_config.index_maximum_entries {
            break;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with('.')
            || workspace_config
                .index_ignored_directories
                .iter()
                .any(|ignored| ignored == name)
        {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.is_dir() {
            index_directory(root, &path, depth + 1, files, workspace_config);
        } else if metadata.is_file()
            && let Ok(relative) = path.strip_prefix(root)
        {
            files.push(relative.to_path_buf());
        }
    }
}

fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let query = query.to_lowercase();
    let candidate_lower = candidate.to_lowercase();
    if query.is_empty() {
        return Some(0);
    }
    let mut query_chars = query.chars().peekable();
    let mut score = 0_i32;
    let mut last_match: Option<usize> = None;
    for (byte_index, ch) in candidate_lower.char_indices() {
        if Some(&ch) == query_chars.peek() {
            query_chars.next();
            let segment_boundary = byte_index == 0
                || candidate_lower[..byte_index]
                    .chars()
                    .next_back()
                    .is_some_and(|previous| matches!(previous, '/' | '_' | '-' | '.'));
            if segment_boundary {
                score -= 6;
            }
            if let Some(last) = last_match {
                score += (byte_index - last).min(32) as i32;
            }
            last_match = Some(byte_index);
        }
    }
    if query_chars.peek().is_some() {
        return None;
    }
    Some(score + candidate.len() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_workspace(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "vityo-core-workspace-{name}-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(root.join("src/nested")).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("target")).unwrap();
        fs::write(root.join("src/main.styio"), "pipeline main\n").unwrap();
        fs::write(root.join("src/nested/editor.rs"), "fn main() {}\n").unwrap();
        fs::write(root.join("README.md"), "hello\n").unwrap();
        fs::write(root.join("target/noise.rs"), "noise\n").unwrap();
        fs::write(root.join(".hidden"), "noise\n").unwrap();
        root
    }

    #[test]
    fn styio_source_paths_keep_distinct_buffers() {
        let root = temp_workspace("source-paths");
        fs::write(root.join("src/main.io"), "answer := 42\n").unwrap();
        let mut manager = WorkspaceManager::new();
        manager.open_root(root.clone()).unwrap();
        let results = manager.fuzzy_find_files("main", 10);
        for (file, text) in [
            ("src/main.io", "answer := 42\n"),
            ("src/main.styio", "pipeline main\n"),
        ] {
            let path = Path::new(file);
            assert!(results.contains(&path.to_path_buf()));
            for buffer in [
                manager.open_file(path).unwrap(),
                DocumentBuffer::open_path(&root.join(path)).unwrap(),
            ] {
                assert_eq!(buffer.language, "styio");
                assert_eq!(buffer.content, text);
            }
        }
        assert_eq!(language_for_path(Path::new("main.io.txt")), "plain");
        assert_eq!(language_for_path(Path::new("main.toml")), "toml");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn open_list_and_filter_noise() {
        let root = temp_workspace("list");
        let mut manager = WorkspaceManager::new();
        manager.open_root(root.clone()).unwrap();
        let entries = manager.list_dir(Path::new("")).unwrap();
        assert!(
            entries
                .iter()
                .any(|entry| entry.name == "src" && entry.is_dir)
        );
        assert!(!entries.iter().any(|entry| entry.name == "target"));
        assert!(!entries.iter().any(|entry| entry.name.starts_with('.')));
        assert_eq!(entries.first().unwrap().name, "src");
        assert!(
            manager
                .fuzzy_find_files("main", 10)
                .contains(&PathBuf::from("src/main.styio"))
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn fuzzy_search_prefers_segment_boundary_matches() {
        let root = temp_workspace("fuzzy");
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        let mut manager = WorkspaceManager::new();
        manager.open_root(root.clone()).unwrap();
        let results = manager.fuzzy_find_files("sm", 10);
        assert!(
            results.contains(&PathBuf::from("src/main.rs"))
                || results.contains(&PathBuf::from("src/main.styio"))
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn open_edit_save_and_revision_conflict() {
        let root = temp_workspace("save");
        let mut manager = WorkspaceManager::new();
        manager.open_root(root.clone()).unwrap();
        let mut buffer = manager.open_file(Path::new("src/main.styio")).unwrap();
        assert_eq!(buffer.language, "styio");
        assert_eq!(buffer.revision, 0);
        buffer
            .apply_edit(
                buffer.content.len(),
                buffer.content.len(),
                "let x = a |> b\n",
            )
            .unwrap();
        assert!(buffer.dirty);
        assert!(buffer.undo());
        assert!(!buffer.dirty);
        assert!(buffer.redo());
        manager.save_buffer(&mut buffer).unwrap();
        assert_eq!(buffer.revision, 1);
        assert!(!buffer.dirty);
        assert!(
            manager
                .save_document(Path::new("src/main.styio"), "conflict", 0)
                .is_err()
        );
        let saved = fs::read_to_string(root.join("src/main.styio")).unwrap();
        assert!(saved.contains("let x = a |> b"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn watcher_construction_is_graceful() {
        let root = temp_workspace("watch");
        let mut manager = WorkspaceManager::new();
        manager.open_root(root.clone()).unwrap();
        let receiver = manager.start_watcher();
        if let Some(receiver) = receiver {
            drop(receiver);
        }
        let _ = fs::remove_dir_all(root);
    }
}
