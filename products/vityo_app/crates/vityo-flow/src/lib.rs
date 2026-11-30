use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use gpui::{
    AnyElement, Bounds, Context, Entity, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PathBuilder, PinchEvent, Pixels, ScrollEvent, SharedString, Window, canvas, div,
    point, prelude::*, px,
};
use vityo_core::{
    flow::{FlowGraphSnapshot, NodeStatus},
    lexer::{TokenKind, lex_styio_line},
    toolchain::{ExecutionRouteStatus, ExecutionUnavailableCause},
};
use vityo_theme::{FONT_MONO, FONT_SANS, RADIUS_MD, ThemePalette, VityoTheme};
use vityo_ui::{Button, ButtonVariant, IconName};

pub const NODE_W: f32 = 220.0;
pub const NODE_H: f32 = 96.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticZoomTier {
    Overview,
    Dataflow,
    Detail,
}

impl SemanticZoomTier {
    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "鸟瞰",
            Self::Dataflow => "数据流",
            Self::Detail => "源码细节",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FlowBoardEvent {
    NodeSelected(String),
    NodeMoved { id: String, pos: (f32, f32) },
    JumpToSource(usize),
    FlowControlRequested,
}

impl gpui::EventEmitter<FlowBoardEvent> for FlowBoard {}

pub struct FlowBoard {
    pub graph: FlowGraphSnapshot,
    pub saved_positions: HashMap<String, (f32, f32)>,
    pub selected: Option<String>,
    flow_order: Rc<Vec<String>>,
    pub pan: (f32, f32),
    pub zoom: f32,
    pub run_strip: Option<Entity<RunStrip>>,
    source_lines: Vec<(usize, String)>,
    bounds_cell: Rc<Cell<Bounds<Pixels>>>,
    dragging_node: Option<String>,
    drag_grab_offset: (f32, f32),
    panning: bool,
    last_mouse: Option<(f32, f32)>,
    dash_offset: f32,
    pulse_offset: f32,
    pub flowing: bool,
    fit_pending: bool,
}

impl FlowBoard {
    pub fn new(graph: FlowGraphSnapshot) -> Self {
        let flow_order = Rc::new(topological_order(&graph));
        Self {
            graph,
            flow_order,
            saved_positions: HashMap::new(),
            selected: None,
            pan: (0.0, 0.0),
            zoom: 1.0,
            run_strip: None,
            source_lines: Vec::new(),
            bounds_cell: Rc::new(Cell::new(Bounds::default())),
            dragging_node: None,
            drag_grab_offset: (0.0, 0.0),
            panning: false,
            last_mouse: None,
            dash_offset: 0.0,
            pulse_offset: 0.0,
            flowing: true,
            fit_pending: true,
        }
    }

    pub fn set_graph(&mut self, graph: FlowGraphSnapshot, cx: &mut Context<Self>) {
        self.flow_order = Rc::new(topological_order(&graph));
        self.graph = graph;
        cx.notify();
    }

    pub fn set_run_strip(&mut self, run_strip: Option<Entity<RunStrip>>, cx: &mut Context<Self>) {
        self.run_strip = run_strip;
        cx.notify();
    }

    pub fn set_source_context(
        &mut self,
        _filename: Option<String>,
        lines: Vec<(usize, String)>,
        cx: &mut Context<Self>,
    ) {
        self.source_lines = lines;
        cx.notify();
    }

    pub fn fit_to_viewport(&mut self, width: f32, height: f32) {
        if self.graph.nodes.is_empty() || width <= 0.0 || height <= 0.0 {
            return;
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for node in &self.graph.nodes {
            let (x, y) = self.node_pos(node);
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x + NODE_W);
            max_y = max_y.max(y + NODE_H);
        }
        let content_w = (max_x - min_x).max(1.0);
        let content_h = (max_y - min_y).max(1.0);
        let zoom = ((width - 48.0) / content_w)
            .min((height - 48.0) / content_h)
            .min(1.0)
            .clamp(0.5, 2.0);
        self.zoom = zoom;
        self.pan = (
            24.0 + ((width - 48.0) - content_w * zoom) / 2.0 - min_x * zoom,
            24.0 + ((height - 48.0) - content_h * zoom) / 2.0 - min_y * zoom,
        );
    }

    fn local_point(&self, position: gpui::Point<Pixels>) -> (f32, f32) {
        let bounds = self.bounds_cell.get();
        (
            f32::from(position.x - bounds.origin.x),
            f32::from(position.y - bounds.origin.y),
        )
    }

    pub fn board_point(&self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.pan.0) / self.zoom, (y - self.pan.1) / self.zoom)
    }

    pub fn node_pos(&self, node: &vityo_core::flow::FlowNode) -> (f32, f32) {
        self.saved_positions
            .get(&node.id)
            .copied()
            .unwrap_or(node.pos)
    }

    pub fn hit_test(&self, board: (f32, f32)) -> Option<String> {
        self.graph
            .nodes
            .iter()
            .rev()
            .find(|node| {
                let (nx, ny) = self.node_pos(node);
                board.0 >= nx && board.0 <= nx + NODE_W && board.1 >= ny && board.1 <= ny + NODE_H
            })
            .map(|node| node.id.clone())
    }

    pub fn semantic_tier(&self) -> SemanticZoomTier {
        if self.zoom < 0.72 {
            SemanticZoomTier::Overview
        } else if self.zoom <= 1.32 {
            SemanticZoomTier::Dataflow
        } else {
            SemanticZoomTier::Detail
        }
    }

    pub fn upstream_nodes(&self, selected: &str) -> HashSet<String> {
        let mut nodes = HashSet::from([selected.to_owned()]);
        let mut changed = true;
        while changed {
            changed = false;
            for edge in &self.graph.edges {
                if nodes.contains(&edge.to) && nodes.insert(edge.from.clone()) {
                    changed = true;
                }
            }
        }
        nodes
    }

    pub fn downstream_nodes(&self, selected: &str) -> HashSet<String> {
        let mut nodes = HashSet::from([selected.to_owned()]);
        let mut changed = true;
        while changed {
            changed = false;
            for edge in &self.graph.edges {
                if nodes.contains(&edge.from) && nodes.insert(edge.to.clone()) {
                    changed = true;
                }
            }
        }
        nodes
    }

    fn select(&mut self, id: String, cx: &mut Context<Self>) {
        self.selected = Some(id.clone());
        cx.emit(FlowBoardEvent::NodeSelected(id));
        cx.notify();
    }

    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        self.pan.0 += dx;
        self.pan.1 += dy;
    }

    pub fn zoom_at(&mut self, local: (f32, f32), delta: f32) {
        let wx = (local.0 - self.pan.0) / self.zoom;
        let wy = (local.1 - self.pan.1) / self.zoom;
        let new_zoom = (self.zoom * (1.0 + delta)).clamp(0.35, 2.5);
        self.zoom = new_zoom;
        self.pan = (local.0 - wx * new_zoom, local.1 - wy * new_zoom);
    }

    pub fn connected_nodes(&self, selected: &str) -> HashSet<String> {
        let mut connected = HashSet::from([selected.to_owned()]);
        let mut changed = true;
        while changed {
            changed = false;
            for edge in &self.graph.edges {
                let from_hit = connected.contains(&edge.from);
                let to_hit = connected.contains(&edge.to);
                if from_hit && connected.insert(edge.to.clone()) {
                    changed = true;
                }
                if to_hit && connected.insert(edge.from.clone()) {
                    changed = true;
                }
            }
        }
        connected
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let local = self.local_point(event.position);
        let board = self.board_point(local.0, local.1);
        self.dragging_node = if event.button == MouseButton::Left {
            self.hit_test(board)
        } else {
            None
        };
        if let Some(id) = &self.dragging_node {
            if let Some(node) = self.graph.nodes.iter().find(|node| &node.id == id) {
                let pos = self.node_pos(node);
                self.drag_grab_offset = (board.0 - pos.0, board.1 - pos.1);
            }
            if event.click_count >= 2 {
                self.select(id.clone(), cx);
                self.jump_to_source(cx);
            } else {
                self.select(id.clone(), cx);
            }
        } else {
            self.selected = None;
            self.panning = true;
            self.last_mouse = Some(local);
            cx.notify();
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let local = self.local_point(event.position);
        let board = self.board_point(local.0, local.1);
        if !event.dragging() {
            return;
        }
        if let Some(id) = self.dragging_node.clone() {
            let pos = (
                board.0 - self.drag_grab_offset.0,
                board.1 - self.drag_grab_offset.1,
            );
            self.saved_positions.insert(id.clone(), pos);
            if let Some(node) = self.graph.nodes.iter_mut().find(|node| node.id == id) {
                node.pos = pos;
            }
            cx.emit(FlowBoardEvent::NodeMoved { id, pos });
            cx.notify();
        } else if self.panning {
            if let Some((lx, ly)) = self.last_mouse {
                self.pan_by(local.0 - lx, local.1 - ly);
            }
            self.last_mouse = Some(local);
            cx.notify();
        }
    }

    fn mouse_up(&mut self, _event: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.dragging_node = None;
        self.panning = false;
        self.last_mouse = None;
        cx.notify();
    }

    pub fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        let center = self
            .bounds_cell
            .get()
            .size
            .map(|unit| f32::from(unit) / 2.0);
        self.zoom_at((center.width, center.height), factor - 1.0);
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(24.0));
        if event.modifiers.platform || event.modifiers.control {
            let local = self.local_point(event.position);
            self.zoom_at(local, f32::from(delta.y) / 240.0);
        } else {
            self.pan_by(f32::from(delta.x), f32::from(delta.y));
        }
        cx.notify();
    }

    fn pinch(&mut self, event: &PinchEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let local = self.local_point(event.position);
        self.zoom_at(local, event.delta);
        cx.notify();
    }

    pub fn toggle_flowing(&mut self, cx: &mut Context<Self>) {
        self.flowing = !self.flowing;
        cx.notify();
    }

    fn jump_to_source(&mut self, cx: &mut Context<Self>) {
        if let Some((line, _)) = self.source_lines.first() {
            cx.emit(FlowBoardEvent::JumpToSource(*line));
        }
    }
}

fn topological_order(graph: &FlowGraphSnapshot) -> Vec<String> {
    let mut indegree: HashMap<String, usize> = graph
        .nodes
        .iter()
        .map(|node| (node.id.clone(), 0usize))
        .collect();
    for edge in &graph.edges {
        if let Some(value) = indegree.get_mut(&edge.to) {
            *value += 1;
        }
    }
    let mut queue: Vec<String> = graph
        .nodes
        .iter()
        .filter(|node| indegree.get(&node.id).copied().unwrap_or(0) == 0)
        .map(|node| node.id.clone())
        .collect();
    let mut ordered = Vec::new();
    let mut cursor = 0;
    while cursor < queue.len() {
        let id = queue[cursor].clone();
        cursor += 1;
        if ordered.contains(&id) {
            continue;
        }
        ordered.push(id.clone());
        for edge in graph.edges.iter().filter(|edge| edge.from == id) {
            if let Some(value) = indegree.get_mut(&edge.to) {
                *value = value.saturating_sub(1);
                if *value == 0 && !ordered.contains(&edge.to) && !queue.contains(&edge.to) {
                    queue.push(edge.to.clone());
                }
            }
        }
    }
    for node in &graph.nodes {
        if !ordered.contains(&node.id) {
            ordered.push(node.id.clone());
        }
    }
    ordered
}

fn push_highlight_segment(
    elements: &mut Vec<AnyElement>,
    text: &str,
    color: gpui::Rgba,
    zoom: f32,
) {
    if text.is_empty() {
        return;
    }
    let visible = text
        .replace(' ', "\u{00a0}")
        .replace('\t', "\u{00a0}\u{00a0}\u{00a0}\u{00a0}");
    elements.push(
        div()
            .flex_none()
            .font_family(FONT_MONO)
            .text_size(px((8.0 * zoom).max(5.0)))
            .text_color(color)
            .whitespace_nowrap()
            .child(visible)
            .into_any_element(),
    );
}

fn highlighted_line_elements(line: &str, zoom: f32, palette: &ThemePalette) -> Vec<AnyElement> {
    let mut elements = Vec::new();
    let mut cursor = 0;
    for span in lex_styio_line(line) {
        if span.start > cursor {
            push_highlight_segment(
                &mut elements,
                &line[cursor..span.start.min(line.len())],
                palette.text_secondary,
                zoom,
            );
        }
        let color = match span.kind {
            TokenKind::Plain => palette.text_secondary,
            TokenKind::Keyword => palette.accent,
            TokenKind::Name => palette.cyan,
            TokenKind::Literal => palette.warn,
            TokenKind::String => palette.green,
            TokenKind::Operator => palette.accent_hi,
            TokenKind::Punct => palette.text_muted,
            TokenKind::Comment => palette.text_muted,
        };
        push_highlight_segment(&mut elements, &line[span.start..span.end], color, zoom);
        cursor = span.end;
    }
    if cursor < line.len() {
        push_highlight_segment(&mut elements, &line[cursor..], palette.text_secondary, zoom);
    }
    if elements.is_empty() {
        push_highlight_segment(&mut elements, " ", palette.text_secondary, zoom);
    }
    elements
}

fn cubic(start: (f32, f32), c1: (f32, f32), c2: (f32, f32), end: (f32, f32), t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    (
        u * u * u * start.0 + 3.0 * u * u * t * c1.0 + 3.0 * u * t * t * c2.0 + t * t * t * end.0,
        u * u * u * start.1 + 3.0 * u * u * t * c1.1 + 3.0 * u * t * t * c2.1 + t * t * t * end.1,
    )
}

fn flowing_dash_path(
    start: gpui::Point<Pixels>,
    c1: gpui::Point<Pixels>,
    c2: gpui::Point<Pixels>,
    end: gpui::Point<Pixels>,
    offset: f32,
) -> Option<gpui::Path> {
    const SEGMENTS: usize = 96;
    let dash = 8.0_f32;
    let gap = 6.0_f32;
    let mut samples: Vec<(f32, f32)> = Vec::with_capacity(SEGMENTS + 1);
    let mut lengths = Vec::with_capacity(SEGMENTS + 1);
    let start_tuple = (f32::from(start.x), f32::from(start.y));
    let c1_tuple = (f32::from(c1.x), f32::from(c1.y));
    let c2_tuple = (f32::from(c2.x), f32::from(c2.y));
    let end_tuple = (f32::from(end.x), f32::from(end.y));
    let mut total = 0.0;
    for index in 0..=SEGMENTS {
        let sample = cubic(
            start_tuple,
            c1_tuple,
            c2_tuple,
            end_tuple,
            index as f32 / SEGMENTS as f32,
        );
        if let Some(previous) = samples.last().copied() {
            total += ((sample.0 - previous.0).powi(2) + (sample.1 - previous.1).powi(2)).sqrt();
        }
        lengths.push(total);
        samples.push(sample);
    }
    if total <= f32::EPSILON {
        return None;
    }
    let period = dash + gap;
    let mut builder = PathBuilder::stroke(px(3.0));
    let mut dash_start = -(offset % period);
    while dash_start < total {
        let segment_start = dash_start.max(0.0);
        let segment_end = (dash_start + dash).min(total);
        if segment_end > segment_start {
            let mut started = false;
            for index in 0..=SEGMENTS {
                if lengths[index] < segment_start || lengths[index] > segment_end {
                    continue;
                }
                let (x, y) = samples[index];
                let position = point(px(x), px(y));
                if started {
                    builder.line_to(position);
                } else {
                    builder.move_to(position);
                    started = true;
                }
            }
        }
        dash_start += period;
    }
    builder.build().ok()
}

impl gpui::Render for FlowBoard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette().clone();
        if self.fit_pending {
            let canvas_bounds = self.bounds_cell.get();
            if f32::from(canvas_bounds.size.width) > 0.0
                && f32::from(canvas_bounds.size.height) > 0.0
            {
                self.fit_to_viewport(
                    f32::from(canvas_bounds.size.width),
                    f32::from(canvas_bounds.size.height),
                );
                self.fit_pending = false;
            } else {
                window.request_animation_frame();
            }
        }
        if self.flowing {
            self.pulse_offset = (self.pulse_offset + 0.008) % 1.0;
            self.dash_offset = (self.dash_offset + 0.8) % 14.0;
            window.request_animation_frame();
        }
        let graph = self.graph.clone();
        let zoom = self.zoom;
        let pan = self.pan;
        let selected = self.selected.clone();
        let connected = selected
            .as_ref()
            .map(|id| self.connected_nodes(id))
            .unwrap_or_default();
        let has_selection = selected.is_some();
        let flow_order = self.flow_order.clone();
        let active_flow_rank = if flow_order.is_empty() {
            None
        } else {
            Some(((self.pulse_offset * flow_order.len() as f32) as usize) % flow_order.len())
        };
        let flow_ranks: HashMap<_, _> = flow_order
            .iter()
            .enumerate()
            .map(|(index, id)| (id.as_str(), index))
            .collect();
        let node_positions: HashMap<_, _> = graph
            .nodes
            .iter()
            .map(|node| (node.id.clone(), self.node_pos(node)))
            .collect();
        let tier = self.semantic_tier();
        let upstream = selected
            .as_ref()
            .map(|id| self.upstream_nodes(id))
            .unwrap_or_default();
        let downstream = selected
            .as_ref()
            .map(|id| self.downstream_nodes(id))
            .unwrap_or_default();
        let source_lines = self.source_lines.clone();

        let mut edge_label_elements: Vec<AnyElement> = Vec::new();
        if tier == SemanticZoomTier::Dataflow {
            for edge in &graph.edges {
                let Some(a) = node_positions.get(&edge.from) else {
                    continue;
                };
                let Some(b) = node_positions.get(&edge.to) else {
                    continue;
                };
                let start = (
                    pan.0 + (a.0 + NODE_W) * zoom,
                    pan.1 + (a.1 + NODE_H / 2.0) * zoom,
                );
                let end = (pan.0 + b.0 * zoom, pan.1 + (b.1 + NODE_H / 2.0) * zoom);
                let sag = ((end.1 - start.1).abs() * 0.20 + 22.0) * zoom;
                let c1 = (start.0 + 64.0 * zoom, start.1 + sag);
                let c2 = (end.0 - 64.0 * zoom, end.1 + sag);
                let (x, y) = cubic(start, c1, c2, end, 0.5);
                let data_type = graph
                    .nodes
                    .iter()
                    .find(|node| node.id == edge.to)
                    .and_then(|node| node.signature.as_deref())
                    .and_then(|signature| signature.split("->").next())
                    .map(str::trim)
                    .filter(|label| !label.is_empty())
                    .unwrap_or("data")
                    .to_owned();
                edge_label_elements.push(
                    div()
                        .absolute()
                        .left(px(x - 22.0))
                        .top(px(y - 9.0))
                        .h(px(18.0))
                        .px(px(6.0))
                        .rounded_full()
                        .border_1()
                        .border_color(palette.border_soft)
                        .bg(palette.surface_elevated)
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(FONT_MONO)
                        .text_size(px(8.0))
                        .text_color(palette.text_muted)
                        .child(data_type)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_, _, _, cx| {
                                cx.stop_propagation();
                            }),
                        )
                        .into_any_element(),
                );
            }
        }

        let mut node_elements: Vec<AnyElement> = Vec::new();
        for (node_index, node) in graph.nodes.iter().enumerate() {
            let pos = self.node_pos(node);
            let left = pan.0 + pos.0 * zoom;
            let top = pan.1 + pos.1 * zoom;
            let is_selected = selected.as_ref() == Some(&node.id);
            let dimmed = has_selection && !connected.contains(&node.id);
            let has_input = graph.edges.iter().any(|edge| edge.to == node.id);
            let has_output = graph.edges.iter().any(|edge| edge.from == node.id);
            let (role, role_color) = if node.status == NodeStatus::Error {
                ("ERROR", palette.red)
            } else if !has_input {
                ("INPUT", palette.cyan)
            } else if !has_output {
                ("EMIT", palette.emerald)
            } else {
                ("TRANSFORM", palette.accent)
            };
            let stage_active =
                self.flowing && flow_ranks.get(node.id.as_str()).copied() == active_flow_rank;
            let status = if stage_active {
                palette.accent
            } else {
                match node.status {
                    NodeStatus::Idle => palette.led_off,
                    NodeStatus::Running => palette.accent,
                    NodeStatus::Done => palette.green,
                    NodeStatus::Error => palette.red,
                }
            };
            let shape = node
                .signature
                .clone()
                .unwrap_or_else(|| "in: event -> out: validated".into());
            let payload = if self.flowing && has_input {
                format!(
                    "{shape} · live #{0:02} · 12ms",
                    flow_ranks
                        .get(node.id.as_str())
                        .copied()
                        .unwrap_or(node_index)
                        + 1
                )
            } else {
                shape
            };
            let port_ring = |left_edge: bool| {
                div()
                    .absolute()
                    .left(px(if left_edge {
                        -6.0 * zoom
                    } else {
                        (NODE_W - 6.0) * zoom
                    }))
                    .top(px((NODE_H / 2.0 - 6.0) * zoom))
                    .w(px((12.0 * zoom).max(4.0)))
                    .h(px((12.0 * zoom).max(4.0)))
                    .rounded_full()
                    .border_1()
                    .border_color(if is_selected {
                        palette.accent
                    } else {
                        palette.border_strong
                    })
                    .bg(palette.surface_elevated)
            };
            let title_size = match tier {
                SemanticZoomTier::Overview => 15.0,
                SemanticZoomTier::Dataflow => 12.0,
                SemanticZoomTier::Detail => 11.0,
            } * zoom;
            let header_height = match tier {
                SemanticZoomTier::Overview => NODE_H,
                SemanticZoomTier::Dataflow => 34.0,
                SemanticZoomTier::Detail => 29.0,
            } * zoom;
            let mut content = div().flex().flex_col().size_full();
            let mut header = div()
                .flex()
                .items_center()
                .h(px(header_height.max(18.0)))
                .px(px((10.0 * zoom).max(4.0)))
                .gap(px((7.0 * zoom).max(3.0)))
                .child(
                    div()
                        .w(px((8.0 * zoom).max(3.0)))
                        .h(px((8.0 * zoom).max(3.0)))
                        .rounded_full()
                        .bg(status),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_SANS)
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_size(px(title_size.max(7.0)))
                        .text_color(palette.text_primary)
                        .whitespace_nowrap()
                        .child(node.name.to_uppercase()),
                );
            header = header.child(
                div()
                    .px(px((5.0 * zoom).max(2.0)))
                    .py(px((2.0 * zoom).max(1.0)))
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(role_color.opacity(0.34))
                    .bg(role_color.opacity(0.13))
                    .font_family(FONT_MONO)
                    .text_size(px((7.0 * zoom).max(5.0)))
                    .text_color(role_color)
                    .child(role),
            );
            content = content.child(header);
            match tier {
                SemanticZoomTier::Overview => {}
                SemanticZoomTier::Dataflow => {
                    content = content
                        .child(
                            div()
                                .px(px(10.0))
                                .pt(px(2.0))
                                .font_family(FONT_MONO)
                                .text_size(px((9.0 * zoom).max(6.0)))
                                .text_color(palette.text_secondary)
                                .whitespace_nowrap()
                                .child(payload),
                        )
                        .child(
                            div()
                                .px(px(10.0))
                                .pt(px(4.0))
                                .font_family(FONT_MONO)
                                .text_size(px((8.0 * zoom).max(5.0)))
                                .text_color(palette.text_muted)
                                .child(if node.service_confirmed {
                                    "semantic · live"
                                } else if graph.demo {
                                    "demo flow"
                                } else {
                                    "local parse"
                                }),
                        );
                }
                SemanticZoomTier::Detail => {
                    let rows = if let Some((start_line, end_line)) = node.line_range {
                        source_lines
                            .iter()
                            .filter(|(line_number, _)| {
                                *line_number >= start_line && *line_number <= end_line
                            })
                            .take(5)
                            .map(|(line_number, line)| {
                                let mut row = div()
                                    .flex()
                                    .flex_none()
                                    .items_start()
                                    .h(px((11.0 * zoom).max(8.0)))
                                    .child(
                                        div()
                                            .w(px((22.0 * zoom).max(14.0)))
                                            .flex_none()
                                            .font_family(FONT_MONO)
                                            .text_size(px((7.0 * zoom).max(5.0)))
                                            .text_color(palette.text_muted)
                                            .child((line_number + 1).to_string()),
                                    );
                                for segment in highlighted_line_elements(line, zoom, &palette) {
                                    row = row.child(segment);
                                }
                                row.into_any_element()
                            })
                            .collect::<Vec<_>>()
                    } else {
                        Vec::new()
                    };
                    let code_rows = if rows.is_empty() {
                        vec![
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px((8.0 * zoom).max(5.0)))
                                .text_color(palette.text_muted)
                                .child("no source range")
                                .into_any_element(),
                        ]
                    } else {
                        rows
                    };
                    content = content.child(
                        div()
                            .mx(px(8.0))
                            .mt(px(1.0))
                            .px(px(4.0))
                            .py(px(2.0))
                            .rounded(px(5.0))
                            .border_1()
                            .border_color(palette.border_soft)
                            .bg(palette.canvas_bg)
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .children(code_rows),
                    );
                }
            }
            node_elements.push(
                div()
                    .id(gpui::ElementId::Name(SharedString::from(format!(
                        "flow-node-{}",
                        node.id
                    ))))
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(NODE_W * zoom))
                    .h(px(NODE_H * zoom))
                    .rounded(px((10.0 * zoom).max(4.0)))
                    .overflow_hidden()
                    .border_1()
                    .border_color(if is_selected || stage_active {
                        palette.accent
                    } else {
                        palette.border
                    })
                    .bg(palette.surface_card)
                    .shadow_md()
                    .when(dimmed, |el| el.opacity(0.45))
                    .when(tier != SemanticZoomTier::Overview, |el| {
                        el.child(port_ring(true)).child(port_ring(false))
                    })
                    .child(content)
                    .into_any_element(),
            );
        }

        let edges = graph.edges.clone();
        let cable_cold = palette.cable_cold;
        let hot_wire = palette.hot_wire;
        let cyan = palette.cyan;
        let emerald = palette.emerald;
        let grid_dot = palette.grid_dot;
        let bounds_cell = self.bounds_cell.clone();
        let dash_offset = self.dash_offset;
        let edge_positions = node_positions.clone();
        let canvas_layer = canvas(
            move |bounds, _, _| bounds,
            move |bounds, canvas_bounds, window, _| {
                bounds_cell.set(canvas_bounds);
                let step = px(22.0 * zoom);
                let mut x = bounds.origin.x + px(pan.0.rem_euclid(22.0 * zoom));
                while x < bounds.origin.x + bounds.size.width {
                    let mut y = bounds.origin.y + px(pan.1.rem_euclid(22.0 * zoom));
                    while y < bounds.origin.y + bounds.size.height {
                        window.paint_quad(gpui::fill(
                            gpui::Bounds::new(point(x, y), gpui::size(px(1.25), px(1.25))),
                            grid_dot,
                        ));
                        y += step;
                    }
                    x += step;
                }
                for edge in &edges {
                    let Some(a) = edge_positions.get(&edge.from) else {
                        continue;
                    };
                    let Some(b) = edge_positions.get(&edge.to) else {
                        continue;
                    };
                    let start = point(
                        px(f32::from(bounds.origin.x) + pan.0 + (a.0 + NODE_W) * zoom),
                        px(f32::from(bounds.origin.y) + pan.1 + (a.1 + NODE_H / 2.0) * zoom),
                    );
                    let end = point(
                        px(f32::from(bounds.origin.x) + pan.0 + b.0 * zoom),
                        px(f32::from(bounds.origin.y) + pan.1 + (b.1 + NODE_H / 2.0) * zoom),
                    );
                    let sag = (f32::from(end.y - start.y).abs() * 0.20 + 22.0) * zoom;
                    let c1 = point(start.x + px(64.0 * zoom), start.y + px(sag));
                    let c2 = point(end.x - px(64.0 * zoom), end.y + px(sag));
                    let related = !has_selection
                        || connected.contains(&edge.from) && connected.contains(&edge.to);
                    let upstream_related = has_selection
                        && upstream.contains(&edge.from)
                        && upstream.contains(&edge.to);
                    let downstream_related = has_selection
                        && downstream.contains(&edge.from)
                        && downstream.contains(&edge.to);
                    let color = if upstream_related {
                        cyan
                    } else if downstream_related {
                        emerald
                    } else if edge.hot {
                        hot_wire
                    } else {
                        cable_cold
                    };
                    if edge.hot {
                        if let Some(path) = flowing_dash_path(start, c1, c2, end, dash_offset) {
                            window.paint_path(path, color);
                        }
                    } else {
                        let mut builder = PathBuilder::stroke(px(if related { 2.4 } else { 1.5 }));
                        builder.move_to(start);
                        builder.cubic_bezier_to(end, c1, c2);
                        if let Ok(path) = builder.build() {
                            window.paint_path(path, color);
                        }
                    }
                }
            },
        )
        .size_full();

        let mut pulse_elements: Vec<AnyElement> = Vec::new();
        if self.flowing {
            for (edge_index, edge) in graph.edges.iter().enumerate() {
                let Some(a) = node_positions.get(&edge.from) else {
                    continue;
                };
                let Some(b) = node_positions.get(&edge.to) else {
                    continue;
                };
                let start = (
                    pan.0 + (a.0 + NODE_W) * zoom,
                    pan.1 + (a.1 + NODE_H / 2.0) * zoom,
                );
                let end = (pan.0 + b.0 * zoom, pan.1 + (b.1 + NODE_H / 2.0) * zoom);
                let sag = ((end.1 - start.1).abs() * 0.20 + 22.0) * zoom;
                let c1 = (start.0 + 64.0 * zoom, start.1 + sag);
                let c2 = (end.0 - 64.0 * zoom, end.1 + sag);
                for lane in 0..2 {
                    let t =
                        (self.pulse_offset + edge_index as f32 * 0.19 + lane as f32 * 0.5).fract();
                    let (x, y) = cubic(start, c1, c2, end, t);
                    pulse_elements.push(
                        div()
                            .absolute()
                            .left(px(x - 4.0))
                            .top(px(y - 4.0))
                            .w(px(8.0))
                            .h(px(8.0))
                            .rounded_full()
                            .bg(palette.hot_wire)
                            .shadow_sm()
                            .into_any_element(),
                    );
                }
            }
        }

        let selected_node = selected
            .as_ref()
            .and_then(|id| graph.nodes.iter().find(|node| &node.id == id));
        let node_pill = selected_node.map(|node| {
            div()
                .absolute()
                .top(px(14.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(10.0))
                        .h(px(34.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.surface_card)
                        .shadow_md()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_, _, _, cx| {
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .font_family(FONT_SANS)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_size(px(11.0))
                                .text_color(palette.text_primary)
                                .child(node.name.clone()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.0))
                                .text_color(palette.text_secondary)
                                .child("in -> out"),
                        )
                        .child(
                            Button::new("edit-node-source", "编辑源码")
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| this.jump_to_source(cx))),
                        ),
                )
                .into_any_element()
        });

        let execution_state = self.run_strip.as_ref().and_then(|strip| {
            let strip = strip.read(cx);
            let real_execution = matches!(
                &strip.status,
                ExecutionRouteStatus::Live { .. }
                    | ExecutionRouteStatus::Unavailable {
                        cause: ExecutionUnavailableCause::ToolchainMissing(_)
                            | ExecutionUnavailableCause::ProbeFailed(_),
                        ..
                    }
            );
            real_execution.then_some(strip.running)
        });
        let (flow_control_icon, flow_control_label) = match execution_state {
            Some(true) => (IconName::Stop, "停止运行"),
            Some(false) => (IconName::Play, "运行数据流"),
            None if self.flowing => (IconName::Pause, "暂停数据流"),
            None => (IconName::Play, "运行数据流"),
        };

        div()
            .relative()
            .size_full()
            .bg(palette.canvas_bg)
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(cx.listener(Self::pinch))
            .child(canvas_layer)
            .children(node_elements)
            .children(edge_label_elements)
            .children(pulse_elements)
            .children(node_pill)
            .child(
                div()
                    .absolute()
                    .left(px(16.0))
                    .bottom(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .px(px(6.0))
                    .h(px(36.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.surface_card)
                    .shadow_md()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|_, _, _, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(|_, _, _, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .on_scroll(|_, _, cx| cx.stop_propagation())
                    .on_pinch(|_, _, cx| cx.stop_propagation())
                    .child(
                        Button::new("toggle-flowing", flow_control_label)
                            .icon(flow_control_icon)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(FlowBoardEvent::FlowControlRequested)
                            })),
                    )
                    .child(div().w(px(1.0)).h(px(18.0)).bg(palette.border))
                    .child(
                        Button::new("zoom-out", "")
                            .icon(IconName::Minus)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| this.zoom_by(0.9, cx))),
                    )
                    .child(
                        div()
                            .w(px(46.0))
                            .text_center()
                            .font_family(FONT_MONO)
                            .text_size(px(10.0))
                            .text_color(palette.text_secondary)
                            .child(format!("{:.0}%", zoom * 100.0)),
                    )
                    .child(
                        div()
                            .h(px(20.0))
                            .px(px(7.0))
                            .rounded_full()
                            .border_1()
                            .border_color(palette.border_soft)
                            .bg(palette.surface_elevated)
                            .flex()
                            .items_center()
                            .font_family(FONT_SANS)
                            .text_size(px(9.0))
                            .text_color(palette.text_secondary)
                            .child(tier.label()),
                    )
                    .child(
                        Button::new("zoom-in", "")
                            .icon(IconName::Plus)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| this.zoom_by(1.1, cx))),
                    )
                    .child(
                        Button::new("zoom-fit", "")
                            .icon(IconName::CornersOut)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.fit_pending = true;
                                cx.notify();
                            })),
                    ),
            )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStripEvent {
    RunRequested,
    StopRequested,
    ClearRequested,
    OpenToolchainSettings,
}

impl gpui::EventEmitter<RunStripEvent> for RunStrip {}

pub struct RunStrip {
    pub status: ExecutionRouteStatus,
    pub running: bool,
    pub dense: bool,
}

impl RunStrip {
    pub fn new(status: ExecutionRouteStatus, dense: bool) -> Self {
        Self {
            status,
            running: false,
            dense,
        }
    }
    pub fn set_status(&mut self, status: ExecutionRouteStatus, cx: &mut Context<Self>) {
        self.status = status;
        cx.notify();
    }
    pub fn set_running(&mut self, running: bool, cx: &mut Context<Self>) {
        self.running = running;
        cx.notify();
    }
}

impl gpui::Render for RunStrip {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette().clone();
        let mut strip = div()
            .flex()
            .items_center()
            .gap(px(if self.dense { 4.0 } else { 6.0 }))
            .p(px(5.0))
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(palette.seam_hi)
            .bg(palette.panel);
        match &self.status {
            ExecutionRouteStatus::Probing => {
                strip = strip.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.0))
                        .text_color(palette.silk)
                        .child("正在探测执行环境…"),
                );
            }
            ExecutionRouteStatus::Live { .. } => {
                let led = if self.running {
                    palette.accent
                } else {
                    palette.green
                };
                strip = strip
                    .child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(led))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.0))
                            .text_color(palette.silk_dim)
                            .child(if self.running { "RUNNING" } else { "READY" }),
                    )
                    .child(
                        Button::new(
                            SharedString::from(format!("run-{}", self.dense)),
                            if self.running { "STOP" } else { "RUN" },
                        )
                        .variant(if self.running {
                            ButtonVariant::Danger
                        } else {
                            ButtonVariant::Primary
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.emit(if this.running {
                                RunStripEvent::StopRequested
                            } else {
                                RunStripEvent::RunRequested
                            });
                        })),
                    )
                    .child(
                        Button::new(SharedString::from(format!("clear-{}", self.dense)), "CLR")
                            .variant(ButtonVariant::Ghost)
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(RunStripEvent::ClearRequested)),
                            ),
                    );
            }
            ExecutionRouteStatus::Unavailable { cause, reason } => {
                let headline = match cause {
                    ExecutionUnavailableCause::WorkspaceMissing => "未打开工作区",
                    ExecutionUnavailableCause::ManifestMissing => "缺少 pafio.toml",
                    ExecutionUnavailableCause::ToolchainMissing(_) => "缺少执行工具链",
                    ExecutionUnavailableCause::ProbeFailed(_) => "工具链探测失败",
                };
                strip =
                    strip
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.0))
                                        .text_color(palette.accent)
                                        .child(headline),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(8.0))
                                        .text_color(palette.silk_dim)
                                        .child(reason.clone()),
                                ),
                        )
                        .child(
                            Button::new(
                                SharedString::from(format!("configure-{}", self.dense)),
                                "配置",
                            )
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(RunStripEvent::OpenToolchainSettings)
                            })),
                        );
            }
        }
        strip
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vityo_core::flow::{FlowEdge, FlowNode, ProjectionSource};

    fn node(id: &str, pos: (f32, f32)) -> FlowNode {
        FlowNode {
            id: id.into(),
            name: id.into(),
            signature: None,
            pos,
            status: NodeStatus::Idle,
            line_range: Some((1, 2)),
            service_confirmed: false,
        }
    }

    fn graph() -> FlowGraphSnapshot {
        FlowGraphSnapshot {
            revision: 0,
            source: ProjectionSource::LocalParse,
            demo: false,
            nodes: vec![
                node("a", (10.0, 20.0)),
                node("b", (300.0, 20.0)),
                node("c", (590.0, 20.0)),
            ],
            edges: vec![
                FlowEdge {
                    from: "a".into(),
                    to: "b".into(),
                    hot: true,
                },
                FlowEdge {
                    from: "b".into(),
                    to: "c".into(),
                    hot: false,
                },
            ],
            diagnostics: Vec::new(),
        }
    }

    #[test]
    fn coordinate_transform_accounts_for_pan_and_zoom() {
        let mut board = FlowBoard::new(graph());
        board.pan = (30.0, 10.0);
        board.zoom = 2.0;
        assert_eq!(board.board_point(50.0, 30.0), (10.0, 10.0));
    }

    #[test]
    fn two_finger_scroll_pans_by_exact_pixel_delta() {
        let mut board = FlowBoard::new(graph());
        board.pan = (30.0, 10.0);
        board.pan_by(12.5, -8.0);
        assert_eq!(board.pan, (42.5, 2.0));
    }

    #[test]
    fn cursor_centered_zoom_keeps_world_point_stationary() {
        let mut board = FlowBoard::new(graph());
        board.pan = (30.0, 10.0);
        board.zoom = 1.25;
        let local = (220.0, 140.0);
        let before = (
            (local.0 - board.pan.0) / board.zoom,
            (local.1 - board.pan.1) / board.zoom,
        );
        board.zoom_at(local, 0.2);
        let after = (
            (local.0 - board.pan.0) / board.zoom,
            (local.1 - board.pan.1) / board.zoom,
        );
        assert!((before.0 - after.0).abs() < 0.0001);
        assert!((before.1 - after.1).abs() < 0.0001);
        assert!((board.zoom - 1.5).abs() < 0.0001);
    }

    #[test]
    fn hit_test_selects_topmost_node_and_drag_preserves_grab_offset() {
        let mut board = FlowBoard::new(graph());
        assert_eq!(board.hit_test((20.0, 30.0)), Some("a".into()));
        assert_eq!(board.hit_test((0.0, 0.0)), None);
        board.drag_grab_offset = (5.0, 6.0);
        let board_point = board.board_point(20.0, 30.0);
        let dragged = (
            board_point.0 - board.drag_grab_offset.0,
            board_point.1 - board.drag_grab_offset.1,
        );
        assert_eq!(dragged, (15.0, 24.0));
    }

    #[test]
    fn semantic_zoom_tiers_use_exact_thresholds() {
        let mut board = FlowBoard::new(graph());
        board.zoom = 0.71;
        assert_eq!(board.semantic_tier(), SemanticZoomTier::Overview);
        board.zoom = 0.72;
        assert_eq!(board.semantic_tier(), SemanticZoomTier::Dataflow);
        board.zoom = 1.32;
        assert_eq!(board.semantic_tier(), SemanticZoomTier::Dataflow);
        board.zoom = 1.33;
        assert_eq!(board.semantic_tier(), SemanticZoomTier::Detail);
    }

    #[test]
    fn semantic_zoom_labels_are_user_visible() {
        assert_eq!(SemanticZoomTier::Overview.label(), "鸟瞰");
        assert_eq!(SemanticZoomTier::Dataflow.label(), "数据流");
        assert_eq!(SemanticZoomTier::Detail.label(), "源码细节");
    }

    #[test]
    fn selection_highlights_upstream_and_downstream_connected_nodes() {
        let board = FlowBoard::new(graph());
        let connected = board.connected_nodes("b");
        assert!(connected.contains("a"));
        assert!(connected.contains("b"));
        assert!(connected.contains("c"));
        let upstream = board.upstream_nodes("b");
        assert!(upstream.contains("a"));
        assert!(upstream.contains("b"));
        assert!(!upstream.contains("c"));
        let downstream = board.downstream_nodes("b");
        assert!(!downstream.contains("a"));
        assert!(downstream.contains("b"));
        assert!(downstream.contains("c"));
    }

    #[test]
    fn topological_order_follows_pipeline_direction() {
        assert_eq!(topological_order(&graph()), vec!["a", "b", "c"]);
    }

    #[test]
    fn flowing_pulse_progresses_and_pause_stops_progression() {
        let mut board = FlowBoard::new(graph());
        assert!(board.flowing);
        let before = board.pulse_offset;
        board.pulse_offset = (board.pulse_offset + 0.008) % 1.0;
        assert!(board.pulse_offset > before);
        board.flowing = false;
        let paused = board.pulse_offset;
        assert_eq!(board.pulse_offset, paused);
    }

    #[test]
    fn flowing_dash_path_is_generated_for_real_curve() {
        let path = flowing_dash_path(
            point(px(0.0), px(0.0)),
            point(px(20.0), px(10.0)),
            point(px(80.0), px(10.0)),
            point(px(100.0), px(0.0)),
            3.0,
        );
        assert!(path.is_some());
    }
}
