use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisOrigin {
    Service,
    Heuristic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    pub column: usize,
    pub end_column: usize,
    pub severity: DiagnosticSeverity,
    pub message: String,
    pub origin: AnalysisOrigin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectionSource {
    SemanticService,
    LocalParse,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeStatus {
    Idle,
    Running,
    Done,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlowNode {
    pub id: String,
    pub name: String,
    pub signature: Option<String>,
    pub pos: (f32, f32),
    pub status: NodeStatus,
    pub line_range: Option<(usize, usize)>,
    pub service_confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowEdge {
    pub from: String,
    pub to: String,
    pub hot: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlowGraphSnapshot {
    pub revision: u64,
    pub source: ProjectionSource,
    pub demo: bool,
    pub nodes: Vec<FlowNode>,
    pub edges: Vec<FlowEdge>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentSymbol {
    pub name: String,
    pub detail: Option<String>,
    pub start_line: usize,
    pub end_line: usize,
}

#[derive(Debug)]
struct RawNode {
    name: String,
    signature: Option<String>,
    line_range: Option<(usize, usize)>,
}

pub fn project_styio_flow(
    source: &str,
    revision: u64,
    lsp_symbols: Option<&[DocumentSymbol]>,
    saved_positions: &HashMap<String, (f32, f32)>,
) -> FlowGraphSnapshot {
    let lines: Vec<&str> = source.lines().collect();
    let mut diagnostics = Vec::new();
    let brace_balance = source.chars().filter(|ch| *ch == '{').count() as isize
        - source.chars().filter(|ch| *ch == '}').count() as isize;
    if brace_balance != 0 {
        let line = lines
            .iter()
            .position(|line| line.trim_start().starts_with("fn "))
            .unwrap_or(0);
        diagnostics.push(Diagnostic {
            line,
            column: 1,
            end_column: lines.get(line).map_or(1, |text| text.len().max(1)),
            severity: DiagnosticSeverity::Error,
            message: "semantic block boundaries are incomplete; flow edges are withheld".to_owned(),
            origin: AnalysisOrigin::Heuristic,
        });
    }

    let mut raw_nodes: Vec<RawNode> = Vec::new();
    let mut raw_edges: Vec<(String, String)> = Vec::new();
    let mut names = HashSet::new();
    let mut function_lines = Vec::new();

    for (line_index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("pipeline ") {
            if let Some(name) = identifier_prefix(rest) {
                push_node(
                    &mut raw_nodes,
                    &mut names,
                    name.to_owned(),
                    Some(format!("pipeline {name}")),
                    Some((line_index, line_index)),
                );
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("fn ") {
            if let Some(name) = identifier_prefix(rest) {
                let end_line = find_block_end(&lines, line_index);
                let signature = trimmed.trim_end_matches('{').trim().to_owned();
                push_node(
                    &mut raw_nodes,
                    &mut names,
                    name.to_owned(),
                    Some(signature),
                    Some((line_index, end_line)),
                );
                function_lines.push((name.to_owned(), line_index, end_line));
            } else {
                diagnostics.push(heuristic_diagnostic(
                    line_index,
                    line,
                    "malformed function declaration",
                ));
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("let ") {
            parse_let_flow(
                rest,
                line_index,
                line,
                brace_balance == 0,
                &mut raw_nodes,
                &mut names,
                &mut raw_edges,
                &mut diagnostics,
            );
        }
    }

    if brace_balance == 0 {
        for (function, start, end) in &function_lines {
            for line in lines.iter().take(*end + 1).skip(*start + 1) {
                for callee in call_names(line) {
                    if callee != *function && names.contains(&callee) {
                        raw_edges.push((function.clone(), callee));
                    }
                }
            }
        }
    }

    raw_edges.sort();
    raw_edges.dedup();

    let projection_source = if lsp_symbols.is_some() {
        ProjectionSource::SemanticService
    } else if raw_nodes.is_empty() {
        ProjectionSource::None
    } else {
        ProjectionSource::LocalParse
    };
    let confirmed: HashSet<&str> = lsp_symbols
        .unwrap_or(&[])
        .iter()
        .map(|symbol| symbol.name.as_str())
        .collect();
    let column_positions = symmetric_column_positions(&raw_nodes, &raw_edges);
    let mut nodes = Vec::with_capacity(raw_nodes.len());
    for raw in raw_nodes.into_iter() {
        let default_pos = column_positions
            .get(&raw.name)
            .copied()
            .unwrap_or((56.0, 220.0));
        let pos = saved_positions
            .get(&raw.name)
            .copied()
            .unwrap_or(default_pos);
        nodes.push(FlowNode {
            id: raw.name.clone(),
            name: raw.name.clone(),
            signature: raw.signature,
            pos,
            status: NodeStatus::Idle,
            line_range: raw.line_range,
            service_confirmed: confirmed.contains(raw.name.as_str()),
        });
    }

    FlowGraphSnapshot {
        revision,
        source: projection_source,
        demo: false,
        nodes,
        edges: raw_edges
            .into_iter()
            .map(|(from, to)| FlowEdge {
                from,
                to,
                hot: false,
            })
            .collect(),
        diagnostics,
    }
}

fn push_node(
    nodes: &mut Vec<RawNode>,
    names: &mut HashSet<String>,
    name: String,
    signature: Option<String>,
    line_range: Option<(usize, usize)>,
) {
    if names.insert(name.clone()) {
        nodes.push(RawNode {
            name,
            signature,
            line_range,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn parse_let_flow(
    rest: &str,
    line_index: usize,
    line: &str,
    syntax_balanced: bool,
    nodes: &mut Vec<RawNode>,
    names: &mut HashSet<String>,
    edges: &mut Vec<(String, String)>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some((binding, rhs)) = rest.split_once(":=").or_else(|| rest.split_once('=')) else {
        diagnostics.push(heuristic_diagnostic(
            line_index,
            line,
            "let binding is missing an assignment operator",
        ));
        return;
    };
    let Some(binding) = identifier_prefix(binding.trim()) else {
        diagnostics.push(heuristic_diagnostic(
            line_index,
            line,
            "let binding has no valid name",
        ));
        return;
    };
    let segments = split_flow_segments(rhs);
    if segments.len() < 2 || segments.iter().any(|segment| !is_flow_segment(segment)) {
        diagnostics.push(heuristic_diagnostic(
            line_index,
            line,
            "flow pipeline contains a malformed segment",
        ));
        return;
    }
    if !syntax_balanced {
        return;
    }
    push_node(
        nodes,
        names,
        binding.to_owned(),
        None,
        Some((line_index, line_index)),
    );
    for segment in &segments {
        let name = segment
            .split('(')
            .next()
            .unwrap_or(segment)
            .trim()
            .to_owned();
        push_node(nodes, names, name, None, Some((line_index, line_index)));
    }
    for pair in segments.windows(2) {
        edges.push((segment_name(pair[0]), segment_name(pair[1])));
    }
    if let Some(last) = segments.last() {
        edges.push((segment_name(last), binding.to_owned()));
    }
}

fn split_flow_segments(rhs: &str) -> Vec<&str> {
    let without_comment = rhs.split("//").next().unwrap_or(rhs);
    without_comment
        .split("|>")
        .flat_map(|part| part.split("->"))
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

fn is_flow_segment(segment: &str) -> bool {
    let name = segment.split('(').next().unwrap_or(segment).trim();
    identifier_prefix(name).is_some_and(|prefix| prefix == name)
}

fn segment_name(segment: &str) -> String {
    segment
        .split('(')
        .next()
        .unwrap_or(segment)
        .trim()
        .to_owned()
}

fn identifier_prefix(text: &str) -> Option<&str> {
    let mut end = 0;
    for (index, ch) in text.char_indices() {
        let valid = if index == 0 {
            ch == '_' || ch.is_alphabetic()
        } else {
            ch == '_' || ch.is_alphanumeric()
        };
        if !valid {
            break;
        }
        end = index + ch.len_utf8();
    }
    (end > 0).then(|| &text[..end])
}

fn find_block_end(lines: &[&str], start: usize) -> usize {
    let mut balance = 0_isize;
    let mut opened = false;
    for (index, line) in lines.iter().enumerate().skip(start) {
        balance += line.chars().filter(|ch| *ch == '{').count() as isize;
        opened |= line.contains('{');
        balance -= line.chars().filter(|ch| *ch == '}').count() as isize;
        if opened && balance <= 0 {
            return index;
        }
    }
    lines.len().saturating_sub(1)
}

fn call_names(line: &str) -> Vec<String> {
    let mut calls = Vec::new();
    let bytes = line.as_bytes();
    for index in 0..bytes.len() {
        if bytes[index] != b'(' {
            continue;
        }
        let prefix = &line[..index];
        let mut start = index;
        for (offset, ch) in prefix.char_indices().rev() {
            if ch == '_' || ch.is_alphanumeric() {
                start = offset;
            } else {
                break;
            }
        }
        if start < index {
            let name = &line[start..index];
            if identifier_prefix(name) == Some(name) && !matches!(name, "if" | "when" | "match") {
                calls.push(name.to_owned());
            }
        }
    }
    calls
}

fn symmetric_column_positions(
    nodes: &[RawNode],
    edges: &[(String, String)],
) -> HashMap<String, (f32, f32)> {
    const COL_STEP: f32 = 264.0;
    const MID_Y: f32 = 220.0;
    const ROW_STEP: f32 = 128.0;

    let layers = layered_positions(nodes, edges);
    let mut columns: HashMap<usize, Vec<&str>> = HashMap::new();
    for node in nodes {
        columns
            .entry(layers.get(&node.name).copied().unwrap_or(0))
            .or_default()
            .push(node.name.as_str());
    }
    let mut positions = HashMap::new();
    for (layer, names) in columns {
        let center_offset = (names.len().saturating_sub(1)) as f32 / 2.0;
        for (row, name) in names.into_iter().enumerate() {
            positions.insert(
                name.to_owned(),
                (
                    56.0 + layer as f32 * COL_STEP,
                    MID_Y + (row as f32 - center_offset) * ROW_STEP,
                ),
            );
        }
    }
    positions
}

fn layered_positions(nodes: &[RawNode], edges: &[(String, String)]) -> HashMap<String, usize> {
    let mut layers: HashMap<String, usize> =
        nodes.iter().map(|node| (node.name.clone(), 0)).collect();
    for _ in 0..nodes.len().max(1) {
        let mut changed = false;
        for (from, to) in edges {
            let next = layers.get(from).copied().unwrap_or(0) + 1;
            if layers.get(to).copied().unwrap_or(0) < next {
                layers.insert(to.clone(), next);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    layers
}

fn heuristic_diagnostic(line: usize, text: &str, message: &str) -> Diagnostic {
    Diagnostic {
        line,
        column: 1,
        end_column: text.len().max(1),
        severity: DiagnosticSeverity::Error,
        message: message.to_owned(),
        origin: AnalysisOrigin::Heuristic,
    }
}

pub fn demo_styio_source() -> &'static str {
    "pipeline renderFlow\nfn normalize(input) {\n  emit input\n}\nfn render(model) {\n  emit model\n}\nfn commit(frame) {\n  emit frame\n}\nlet renderFlow = source |> normalize |> render -> commit\n"
}

pub fn demo_flow_snapshot() -> FlowGraphSnapshot {
    let mut snapshot = project_styio_flow(demo_styio_source(), 0, None, &HashMap::new());
    snapshot.demo = true;
    snapshot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_pipeline_projects_layered_graph() {
        let snapshot = project_styio_flow(demo_styio_source(), 7, None, &HashMap::new());
        assert_eq!(snapshot.revision, 7);
        assert_eq!(snapshot.source, ProjectionSource::LocalParse);
        assert!(!snapshot.demo);
        assert!(snapshot.diagnostics.is_empty());
        for name in ["renderFlow", "normalize", "render", "commit", "source"] {
            assert!(
                snapshot.nodes.iter().any(|node| node.name == name),
                "{name}"
            );
        }
        assert!(
            snapshot
                .edges
                .iter()
                .any(|edge| edge.from == "source" && edge.to == "normalize")
        );
        assert!(
            snapshot
                .edges
                .iter()
                .any(|edge| edge.from == "normalize" && edge.to == "render")
        );
        assert!(
            snapshot
                .edges
                .iter()
                .any(|edge| edge.from == "render" && edge.to == "commit")
        );
        assert!(
            snapshot
                .edges
                .iter()
                .any(|edge| edge.from == "commit" && edge.to == "renderFlow")
        );
        let source_x = snapshot
            .nodes
            .iter()
            .find(|node| node.name == "source")
            .unwrap()
            .pos
            .0;
        let commit_x = snapshot
            .nodes
            .iter()
            .find(|node| node.name == "commit")
            .unwrap()
            .pos
            .0;
        assert!(commit_x > source_x);
    }

    #[test]
    fn default_layout_uses_regular_centered_columns() {
        let snapshot = project_styio_flow(demo_styio_source(), 0, None, &HashMap::new());
        let mut by_x: HashMap<i64, Vec<f32>> = HashMap::new();
        for node in &snapshot.nodes {
            by_x.entry(node.pos.0 as i64).or_default().push(node.pos.1);
        }
        assert!(by_x.values().all(|ys| {
            let mut ys = ys.clone();
            ys.sort_by(|left, right| left.partial_cmp(right).unwrap());
            let mean = ys.iter().sum::<f32>() / ys.len() as f32;
            (mean - 220.0).abs() < 0.01
                && ys
                    .windows(2)
                    .all(|pair| (pair[1] - pair[0] - 128.0).abs() < 0.01)
        }));
        assert!(
            snapshot
                .nodes
                .iter()
                .all(|node| ((node.pos.0 - 56.0) / 264.0).fract().abs() < 0.01)
        );
    }

    #[test]
    fn saved_positions_are_respected() {
        let mut positions = HashMap::new();
        positions.insert("normalize".to_owned(), (333.0, 222.0));
        let snapshot = project_styio_flow(demo_styio_source(), 0, None, &positions);
        let node = snapshot
            .nodes
            .iter()
            .find(|node| node.name == "normalize")
            .unwrap();
        assert_eq!(node.pos, (333.0, 222.0));
    }

    #[test]
    fn lsp_symbols_confirm_matching_nodes() {
        let symbols = vec![DocumentSymbol {
            name: "normalize".to_owned(),
            detail: Some("fn".to_owned()),
            start_line: 1,
            end_line: 3,
        }];
        let snapshot = project_styio_flow(demo_styio_source(), 2, Some(&symbols), &HashMap::new());
        assert_eq!(snapshot.source, ProjectionSource::SemanticService);
        assert!(
            snapshot
                .nodes
                .iter()
                .find(|node| node.name == "normalize")
                .unwrap()
                .service_confirmed
        );
        assert!(
            !snapshot
                .nodes
                .iter()
                .find(|node| node.name == "commit")
                .unwrap()
                .service_confirmed
        );
    }

    #[test]
    fn unbalanced_syntax_withholds_edges_and_reports_heuristic_error() {
        let source = "pipeline broken\nfn open( {\nlet x = a |> b\n";
        let snapshot = project_styio_flow(source, 0, None, &HashMap::new());
        assert!(snapshot.edges.is_empty());
        assert!(
            snapshot
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.origin == AnalysisOrigin::Heuristic
                    && diagnostic.severity == DiagnosticSeverity::Error)
        );
    }

    #[test]
    fn malformed_pipeline_line_reports_error_without_inventing_edges() {
        let snapshot = project_styio_flow(
            "pipeline p\nlet x = |> normalize\n",
            0,
            None,
            &HashMap::new(),
        );
        assert!(snapshot.edges.is_empty());
        assert!(!snapshot.diagnostics.is_empty());
    }

    #[test]
    fn demo_snapshot_is_explicitly_demo() {
        let snapshot = demo_flow_snapshot();
        assert!(snapshot.demo);
        assert!(!snapshot.nodes.is_empty());
    }
}
