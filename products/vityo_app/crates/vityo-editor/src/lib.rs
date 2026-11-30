use std::ops::Range;

use gpui::{
    App, Bounds, Context, Entity, EntityInputHandler, FocusHandle, Focusable, MouseButton,
    MouseDownEvent, Pixels, ScrollHandle, UTF16Selection, Window, actions, div, prelude::*, px,
};
use vityo_core::{
    flow::Diagnostic,
    lexer::{TokenKind, lex_styio_line, lex_toml_line},
    workspace::DocumentBuffer,
};
use vityo_flow::RunStrip;
use vityo_theme::{FONT_MONO, VityoTheme};

actions!(
    vityo_editor,
    [
        EditorBackspace,
        EditorDelete,
        EditorLeft,
        EditorRight,
        EditorUp,
        EditorDown,
        EditorHome,
        EditorEnd,
        EditorSelectAll,
        EditorPaste,
        EditorCut,
        EditorCopy,
        EditorUndo,
        EditorRedo,
        EditorSave,
        EditorEnter,
        EditorTabKey,
    ]
);

#[derive(Debug, Clone, PartialEq)]
pub enum EditorEvent {
    Changed,
    SaveRequested,
    SelectTab(String),
    CloseTab(String),
    JumpToLine(usize),
}

impl gpui::EventEmitter<EditorEvent> for CodeEditor {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorTab {
    pub id: String,
    pub name: String,
    pub dirty: bool,
    pub active: bool,
}

/// Cursor/selection state whose text and undo history are owned solely by DocumentBuffer.
#[derive(Debug, Clone)]
pub struct EditorState {
    pub buffer: DocumentBuffer,
    pub cursor: usize,
    pub selection: Range<usize>,
}

impl EditorState {
    pub fn new(buffer: DocumentBuffer) -> Self {
        let cursor = buffer.content.len();
        Self {
            buffer,
            cursor,
            selection: cursor..cursor,
        }
    }

    pub fn content(&self) -> &str {
        &self.buffer.content
    }

    fn selected_or_cursor(&self) -> Range<usize> {
        if self.selection.is_empty() {
            self.cursor..self.cursor
        } else {
            self.selection.clone()
        }
    }

    pub fn insert(&mut self, text: &str) {
        let range = self.selected_or_cursor();
        if self.buffer.apply_edit(range.start, range.end, text).is_ok() {
            self.cursor = range.start + text.len();
            self.selection = self.cursor..self.cursor;
        }
    }

    pub fn newline(&mut self) {
        let content = self.buffer.content.clone();
        let line_start = content[..self.cursor].rfind('\n').map_or(0, |i| i + 1);
        let indent: String = content[line_start..self.cursor]
            .chars()
            .take_while(|c| *c == ' ')
            .collect();
        self.insert(&format!("\n{indent}"));
    }

    pub fn backspace(&mut self) {
        if !self.selection.is_empty() {
            self.insert("");
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let end = self.cursor;
        let start = self.buffer.content[..end]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i);
        if self.buffer.apply_edit(start, end, "").is_ok() {
            self.cursor = start;
            self.selection = start..start;
        }
    }

    pub fn delete(&mut self) {
        if !self.selection.is_empty() {
            self.insert("");
            return;
        }
        if self.cursor >= self.buffer.content.len() {
            return;
        }
        let end = self.cursor
            + self.buffer.content[self.cursor..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        let _ = self.buffer.apply_edit(self.cursor, end, "");
    }

    pub fn undo(&mut self) {
        if self.buffer.undo() {
            self.cursor = self.buffer.content.len();
            self.selection = self.cursor..self.cursor;
        }
    }

    pub fn redo(&mut self) {
        if self.buffer.redo() {
            self.cursor = self.buffer.content.len();
            self.selection = self.cursor..self.cursor;
        }
    }

    pub fn move_left(&mut self) {
        self.cursor = self.buffer.content[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i);
        self.selection = self.cursor..self.cursor;
    }
    pub fn move_right(&mut self) {
        self.cursor = self.buffer.content[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |c| self.cursor + c.len_utf8());
        self.selection = self.cursor..self.cursor;
    }
    pub fn move_home(&mut self) {
        self.cursor = self.buffer.content[..self.cursor]
            .rfind('\n')
            .map_or(0, |i| i + 1);
        self.selection = self.cursor..self.cursor;
    }
    pub fn move_end(&mut self) {
        self.cursor = self.buffer.content[self.cursor..]
            .find('\n')
            .map_or(self.buffer.content.len(), |i| self.cursor + i);
        self.selection = self.cursor..self.cursor;
    }
    pub fn move_vertical(&mut self, down: bool) {
        let (line, col) = self.line_col();
        let target = if down {
            line + 1
        } else {
            line.saturating_sub(1)
        };
        self.jump_to_line_col(target, col);
    }
    pub fn jump_to_line_col(&mut self, line: usize, col: usize) {
        let mut offset = 0;
        let lines: Vec<&str> = self.buffer.content.split_inclusive('\n').collect();
        for text in lines.iter().take(line) {
            offset += text.len();
        }
        let line_text = lines.get(line).copied().unwrap_or("");
        let mut col_offset = 0;
        for (count, ch) in line_text.trim_end_matches('\n').chars().enumerate() {
            if count == col {
                break;
            }
            col_offset += ch.len_utf8();
        }
        self.cursor = (offset + col_offset).min(self.buffer.content.len());
        self.selection = self.cursor..self.cursor;
    }
    pub fn line_col_at(&self, offset: usize) -> (usize, usize) {
        let before = &self.buffer.content[..offset.min(self.buffer.content.len())];
        let line = before.matches('\n').count();
        let start = before.rfind('\n').map_or(0, |i| i + 1);
        (line, before[start..].chars().count())
    }

    pub fn line_col(&self) -> (usize, usize) {
        self.line_col_at(self.cursor)
    }
    pub fn line_count(&self) -> usize {
        self.buffer.content.split('\n').count()
    }
}

pub struct CodeEditor {
    focus_handle: FocusHandle,
    pub state: EditorState,
    pub diagnostics: Vec<Diagnostic>,
    pub tabs: Vec<EditorTab>,
    pub run_strip: Option<Entity<RunStrip>>,
    marked_range: Option<Range<usize>>,
    scroll_handle: ScrollHandle,
}

impl CodeEditor {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            state: EditorState::new(DocumentBuffer::demo("untitled.styio", "")),
            diagnostics: Vec::new(),
            tabs: Vec::new(),
            run_strip: None,
            marked_range: None,
            scroll_handle: ScrollHandle::new(),
        }
    }

    pub fn set_buffer(&mut self, buffer: DocumentBuffer, cx: &mut Context<Self>) {
        self.state = EditorState::new(buffer);
        cx.notify();
    }

    pub fn sync_buffer_preserving_view(&mut self, buffer: DocumentBuffer, cx: &mut Context<Self>) {
        self.state.buffer = buffer;
        self.state.cursor = self.state.cursor.min(self.state.buffer.content.len());
        while !self
            .state
            .buffer
            .content
            .is_char_boundary(self.state.cursor)
        {
            self.state.cursor -= 1;
        }
        let end = self
            .state
            .selection
            .end
            .min(self.state.buffer.content.len());
        let start = self.state.selection.start.min(end);
        self.state.selection = start..end;
        cx.notify();
    }

    pub fn set_tabs(&mut self, tabs: Vec<EditorTab>, cx: &mut Context<Self>) {
        self.tabs = tabs;
        cx.notify();
    }

    pub fn set_diagnostics(&mut self, diagnostics: Vec<Diagnostic>, cx: &mut Context<Self>) {
        self.diagnostics = diagnostics;
        cx.notify();
    }

    pub fn set_run_strip(&mut self, run_strip: Option<Entity<RunStrip>>, cx: &mut Context<Self>) {
        self.run_strip = run_strip;
        cx.notify();
    }

    pub fn jump_to_line(&mut self, line: usize, cx: &mut Context<Self>) {
        let zero_based = line.saturating_sub(1);
        self.state.jump_to_line_col(zero_based, 0);
        self.scroll_handle.scroll_to_item(zero_based);
        cx.emit(EditorEvent::JumpToLine(line));
        cx.notify();
    }

    pub fn place_cursor_line_col(&mut self, line: usize, col: usize, cx: &mut Context<Self>) {
        self.state.jump_to_line_col(line, col);
        cx.notify();
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    fn save(&mut self, _: &EditorSave, _window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(EditorEvent::SaveRequested);
    }

    fn undo(&mut self, _: &EditorUndo, _window: &mut Window, cx: &mut Context<Self>) {
        self.state.undo();
        self.changed(cx);
    }

    fn redo(&mut self, _: &EditorRedo, _window: &mut Window, cx: &mut Context<Self>) {
        self.state.redo();
        self.changed(cx);
    }

    fn mutate(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut EditorState)) {
        f(&mut self.state);
        self.changed(cx);
    }

    fn line_clicked(
        &mut self,
        line: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bounds = self.scroll_handle.bounds();
        let x = f32::from(event.position.x - bounds.origin.x);
        let text_x = (x - 58.0 - 8.0).max(0.0);
        let col = (text_x / 7.2).round() as usize;
        self.state.jump_to_line_col(line, col);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        self.state.buffer.content[..offset.min(self.state.buffer.content.len())]
            .encode_utf16()
            .count()
    }
    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut count = 0;
        let mut bytes = 0;
        for ch in self.state.buffer.content.chars() {
            if count >= offset {
                break;
            }
            count += ch.len_utf16();
            bytes += ch.len_utf8();
        }
        bytes
    }
    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range.start)..self.offset_from_utf16(range.end)
    }
    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }
}

impl EntityInputHandler for CodeEditor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.state.buffer.content.get(range)?.to_string())
    }
    fn selected_text_range(
        &mut self,
        _ignore: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.state.selection),
            reversed: false,
        })
    }
    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.selection = self.range_from_utf16(&range_utf16);
        self.state.cursor = self.state.selection.end;
        cx.notify();
    }
    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.state.buffer.content.encode_utf16().count())
    }
    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range.clone()
    }
    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .map(|range| self.range_from_utf16(&range))
            .or_else(|| {
                self.marked_range
                    .clone()
                    .map(|range| self.range_from_utf16(&range))
            })
            .unwrap_or_else(|| self.state.selected_or_cursor());
        self.state.selection = range.clone();
        self.state.cursor = range.end;
        self.state.insert(new_text);
        self.marked_range = None;
        self.changed(cx);
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let byte_start = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range).start)
            .or_else(|| {
                self.marked_range
                    .clone()
                    .map(|range| self.range_from_utf16(&range).start)
            })
            .unwrap_or_else(|| self.state.selected_or_cursor().start);
        self.replace_text_in_range(range_utf16, new_text, window, cx);
        if !new_text.is_empty() {
            let byte_range = byte_start..byte_start + new_text.len();
            self.marked_range = Some(self.range_to_utf16(&byte_range));
        }
    }
    fn bounds_for_range(
        &mut self,
        _range: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(bounds)
    }
    fn selection_bounds_for_range(
        &mut self,
        _range: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        vec![bounds]
    }
    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let bounds = self.scroll_handle.bounds();
        let local_y = f32::from(point.y - bounds.origin.y);
        let local_x = f32::from(point.x - bounds.origin.x);
        let scroll_y = f32::from(self.scroll_handle.offset().y);
        let line = ((local_y - scroll_y - 8.0) / 20.0).max(0.0) as usize;
        let col = ((local_x - 66.0).max(0.0) / 7.2).round() as usize;
        let mut state = self.state.clone();
        state.jump_to_line_col(line, col);
        Some(self.offset_to_utf16(state.cursor))
    }
}

impl Focusable for CodeEditor {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl gpui::Render for CodeEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette().clone();
        let focused = self.focus_handle(cx).is_focused(_window);
        let (line, col) = self.state.line_col();
        let lang = self.state.buffer.language.clone();
        let lines: Vec<(usize, String)> = self
            .state
            .buffer
            .content
            .split('\n')
            .enumerate()
            .map(|(i, l)| (i, l.to_owned()))
            .collect();
        let active_diagnostic = self.diagnostics.first().cloned();
        let selection_start = self.state.selection.start.min(self.state.selection.end);
        let selection_end = self.state.selection.start.max(self.state.selection.end);
        let selection_start_lc = self.state.line_col_at(selection_start);
        let selection_end_lc = self.state.line_col_at(selection_end);
        let line_rows: Vec<_> = lines
            .iter()
            .map(|(line_index, text)| {
                let active = *line_index == line;
                let clicked_line = *line_index;
                let has_diagnostic = self.diagnostics.iter().any(|d| d.line == *line_index);
                let diagnostic_color =
                    self.diagnostics
                        .iter()
                        .find(|d| d.line == *line_index)
                        .map(|diagnostic| match diagnostic.severity {
                            vityo_core::flow::DiagnosticSeverity::Error => palette.red,
                            vityo_core::flow::DiagnosticSeverity::Warning => palette.accent,
                            vityo_core::flow::DiagnosticSeverity::Info => palette.yellow,
                        });
                let mut row = div()
                    .id(("editor-line", *line_index))
                    .flex()
                    .h(px(20.0))
                    .font_family(FONT_MONO)
                    .text_size(px(12.0))
                    .w_full()
                    .whitespace_nowrap()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event, window, cx| {
                            this.line_clicked(clicked_line, event, window, cx)
                        }),
                    );
                if active {
                    row = row.bg(palette.panel_hi);
                }
                row = row.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_end()
                        .gap(px(4.0))
                        .w(px(58.0))
                        .h_full()
                        .px(px(6.0))
                        .border_r_1()
                        .border_color(palette.gutter_rule)
                        .bg(palette.recess)
                        .font_family(FONT_MONO)
                        .text_size(px(10.0))
                        .text_color(if *line_index == line {
                            palette.accent
                        } else {
                            palette.silk_dim
                        })
                        .when(has_diagnostic, |row| {
                            row.child(
                                div()
                                    .w(px(5.0))
                                    .h(px(5.0))
                                    .rounded_full()
                                    .bg(diagnostic_color.unwrap_or(palette.red)),
                            )
                        })
                        .child((line_index + 1).to_string()),
                );
                let line_len = text.chars().count();
                let mut code = div().relative().flex().h_full().pl(px(8.0)).min_w_full();
                if selection_start != selection_end
                    && *line_index >= selection_start_lc.0
                    && *line_index <= selection_end_lc.0
                {
                    let start_col = if *line_index == selection_start_lc.0 {
                        selection_start_lc.1
                    } else {
                        0
                    };
                    let end_col = if *line_index == selection_end_lc.0 {
                        selection_end_lc.1
                    } else {
                        line_len.max(1)
                    };
                    if end_col > start_col {
                        let mut selection_color = palette.accent;
                        selection_color.a = 0.28;
                        code = code.child(
                            div()
                                .absolute()
                                .left(px(8.0 + start_col as f32 * 7.2))
                                .top(px(2.0))
                                .w(px(((end_col - start_col).max(1)) as f32 * 7.2))
                                .h(px(16.0))
                                .rounded(px(2.0))
                                .bg(selection_color),
                        );
                    }
                }
                let spans = if self.state.buffer.language == "toml" {
                    lex_toml_line(text)
                } else {
                    lex_styio_line(text)
                };
                if text.is_empty() {
                    code = code.child(div().text_color(palette.bone).child(" ".to_owned()));
                } else {
                    for span in spans {
                        code = code.child(
                            div()
                                .text_color(token_color(span.kind, &palette))
                                .child(text[span.start..span.end].to_owned()),
                        );
                    }
                }
                if active && focused {
                    code = code.child(
                        div()
                            .absolute()
                            .left(px(8.0 + col as f32 * 7.2))
                            .top(px(2.0))
                            .w(px(2.0))
                            .h(px(16.0))
                            .bg(palette.accent),
                    );
                }
                row.child(code)
            })
            .collect();
        let dirty = self.state.buffer.dirty;
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(palette.bed)
            .track_focus(&self.focus_handle(cx))
            .key_context("CodeEditor")
            .on_action(cx.listener(|this, _: &EditorBackspace, _w, cx| {
                this.mutate(cx, EditorState::backspace)
            }))
            .on_action(
                cx.listener(|this, _: &EditorDelete, _w, cx| this.mutate(cx, EditorState::delete)),
            )
            .on_action(
                cx.listener(|this, _: &EditorLeft, _w, cx| this.mutate(cx, EditorState::move_left)),
            )
            .on_action(
                cx.listener(|this, _: &EditorRight, _w, cx| {
                    this.mutate(cx, EditorState::move_right)
                }),
            )
            .on_action(
                cx.listener(|this, _: &EditorUp, _w, cx| {
                    this.mutate(cx, |s| s.move_vertical(false))
                }),
            )
            .on_action(cx.listener(|this, _: &EditorDown, _w, cx| {
                this.mutate(cx, |s| s.move_vertical(true))
            }))
            .on_action(
                cx.listener(|this, _: &EditorHome, _w, cx| this.mutate(cx, EditorState::move_home)),
            )
            .on_action(
                cx.listener(|this, _: &EditorEnd, _w, cx| this.mutate(cx, EditorState::move_end)),
            )
            .on_action(
                cx.listener(|this, _: &EditorEnter, _w, cx| this.mutate(cx, EditorState::newline)),
            )
            .on_action(
                cx.listener(|this, _: &EditorTabKey, _w, cx| this.mutate(cx, |s| s.insert("  "))),
            )
            .on_action(cx.listener(|this, _: &EditorSelectAll, _w, cx| {
                this.state.selection = 0..this.state.buffer.content.len();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &EditorCopy, _w, cx| {
                if !this.state.selection.is_empty() {
                    let text = this.state.buffer.content[this.state.selection.clone()].to_owned();
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                }
            }))
            .on_action(cx.listener(|this, _: &EditorCut, _w, cx| {
                if !this.state.selection.is_empty() {
                    let text = this.state.buffer.content[this.state.selection.clone()].to_owned();
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                    this.mutate(cx, |s| s.insert(""));
                }
            }))
            .on_action(cx.listener(|this, _: &EditorPaste, _w, cx| {
                if let Some(item) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    this.mutate(cx, |s| s.insert(&item));
                }
            }))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::save))
            .child(
                div().flex().flex_1().overflow_hidden().child(
                    div()
                        .id("editor-scroll")
                        .flex_1()
                        .h_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll_handle)
                        .py(px(8.0))
                        .children(line_rows),
                ),
            )
            .when_some(active_diagnostic, |parent, diagnostic| {
                let line_number = diagnostic.line + 1;
                parent.child(
                    div()
                        .id("diagnostic-strip")
                        .flex()
                        .items_center()
                        .h(px(28.0))
                        .px(px(8.0))
                        .gap(px(8.0))
                        .border_t_1()
                        .border_color(palette.seam_hi)
                        .bg(palette.panel)
                        .child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(
                            match diagnostic.severity {
                                vityo_core::flow::DiagnosticSeverity::Error => palette.red,
                                vityo_core::flow::DiagnosticSeverity::Warning => palette.accent,
                                vityo_core::flow::DiagnosticSeverity::Info => palette.yellow,
                            },
                        ))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.0))
                                .text_color(palette.silk)
                                .child(format!(
                                    "{}:{}  {}",
                                    line_number,
                                    diagnostic.column + 1,
                                    diagnostic.message
                                )),
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.jump_to_line(line_number, cx)),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(24.0))
                    .px(px(8.0))
                    .gap(px(12.0))
                    .border_t_1()
                    .border_color(palette.seam_hi)
                    .bg(palette.panel)
                    .font_family(FONT_MONO)
                    .text_size(px(10.0))
                    .text_color(palette.silk)
                    .child(format!("{lang} · UTF-8"))
                    .child(format!("Ln {}, Col {}", line + 1, col + 1))
                    .child(format!(
                        "{} 行 · {} B",
                        self.state.line_count(),
                        self.state.buffer.content.len()
                    ))
                    .child(if self.state.buffer.demo {
                        "演示缓冲"
                    } else if dirty {
                        "未保存"
                    } else {
                        "已保存"
                    }),
            )
    }
}

fn token_color(kind: TokenKind, palette: &vityo_theme::ThemePalette) -> gpui::Rgba {
    match kind {
        TokenKind::Keyword => palette.accent,
        TokenKind::Name => palette.yellow,
        TokenKind::Literal | TokenKind::String => palette.green,
        TokenKind::Operator => palette.accent_hi,
        TokenKind::Comment => palette.silk_dim,
        TokenKind::Punct => palette.silk,
        TokenKind::Plain => palette.bone,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(text: &str) -> EditorState {
        EditorState::new(DocumentBuffer::demo("test.styio", text))
    }

    #[test]
    fn utf8_insert_delete_and_cursor_math() {
        let mut s = state("a雪b");
        s.cursor = 1;
        s.selection = 1..1;
        s.insert("雨");
        assert_eq!(s.content(), "a雨雪b");
        assert_eq!(s.cursor, 4);
        s.delete();
        assert_eq!(s.content(), "a雨b");
    }

    #[test]
    fn newline_backspace_joins_lines_and_indents() {
        let mut s = state("  ab");
        s.cursor = 4;
        s.newline();
        assert_eq!(s.content(), "  ab\n  ");
        s.backspace();
        s.backspace();
        s.backspace();
        assert_eq!(s.content(), "  ab");
    }

    #[test]
    fn vertical_home_end_and_jump() {
        let mut s = state("one\ntwo\nthree");
        s.jump_to_line_col(1, 2);
        assert_eq!(s.line_col(), (1, 2));
        s.move_vertical(true);
        assert_eq!(s.line_col(), (2, 2));
        s.move_home();
        assert_eq!(s.line_col(), (2, 0));
        s.move_end();
        assert_eq!(s.line_col(), (2, 5));
    }

    #[test]
    fn undo_redo_are_document_buffer_truth() {
        let mut s = state("a");
        s.insert("b");
        assert!(s.buffer.dirty);
        s.undo();
        assert_eq!(s.content(), "a");
        assert!(!s.buffer.dirty);
        s.redo();
        assert_eq!(s.content(), "ab");
        assert!(s.buffer.dirty);
    }

    #[test]
    fn click_line_column_uses_character_cells() {
        let mut s = state("one\ntwo");
        s.jump_to_line_col(1, (14.4f32 / 7.2).round() as usize);
        assert_eq!(s.line_col(), (1, 2));
    }
}
