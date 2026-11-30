use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteCommand {
    ToggleTheme,
    ShowFlow,
    ShowCode,
    OpenWorkspace,
    Run,
    Test,
    ToggleSettings,
}

impl PaletteCommand {
    pub fn label(self) -> &'static str {
        match self {
            Self::ToggleTheme => "切换日/夜主题",
            Self::ShowFlow => "切换 FLOW",
            Self::ShowCode => "切换 代码",
            Self::OpenWorkspace => "打开工作区",
            Self::Run => "运行 pafio run",
            Self::Test => "运行测试 pafio test",
            Self::ToggleSettings => "切换设置面板",
        }
    }
    pub const ALL: [Self; 7] = [
        Self::ToggleTheme,
        Self::ShowFlow,
        Self::ShowCode,
        Self::OpenWorkspace,
        Self::Run,
        Self::Test,
        Self::ToggleSettings,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteItem {
    Command(PaletteCommand),
    File(PathBuf),
}

impl PaletteItem {
    pub fn label(&self) -> String {
        match self {
            Self::Command(command) => command.label().to_owned(),
            Self::File(path) => path.display().to_string(),
        }
    }
}

pub fn fuzzy_match(query: &str, candidate: &str) -> bool {
    let query = query.to_lowercase();
    let candidate = candidate.to_lowercase();
    let mut chars = candidate.chars();
    query.chars().all(|needle| chars.any(|c| c == needle))
}

pub fn filter_palette(query: &str, files: Vec<PathBuf>, limit: usize) -> Vec<PaletteItem> {
    let mut items: Vec<PaletteItem> = PaletteCommand::ALL
        .into_iter()
        .filter(|command| query.trim().is_empty() || fuzzy_match(query, command.label()))
        .map(PaletteItem::Command)
        .collect();
    items.extend(files.into_iter().map(PaletteItem::File));
    items.truncate(limit);
    items
}

pub fn move_selection(index: usize, len: usize, down: bool) -> usize {
    if len == 0 {
        0
    } else if down {
        (index + 1) % len
    } else {
        (index + len - 1) % len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_combines_commands_and_files() {
        let items = filter_palette("pafio", vec![PathBuf::from("src/main.styio")], 20);
        assert!(
            items
                .iter()
                .any(|item| matches!(item, PaletteItem::Command(PaletteCommand::Run)))
        );
        assert!(
            items
                .iter()
                .any(|item| matches!(item, PaletteItem::Command(PaletteCommand::Test)))
        );
    }

    #[test]
    fn fuzzy_matching_is_subsequence() {
        assert!(fuzzy_match("pf", "pafio"));
        assert!(!fuzzy_match("qp", "pafio"));
    }

    #[test]
    fn selection_wraps() {
        assert_eq!(move_selection(0, 3, false), 2);
        assert_eq!(move_selection(2, 3, true), 0);
        assert_eq!(move_selection(0, 0, true), 0);
    }
}
