use std::{
    collections::HashMap,
    io::{Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::Receiver,
    },
    thread,
};

use serde_json::{Value, json};
use vityo_runtime_config::runtime_config;

use crate::{
    CoreError,
    flow::{Diagnostic, DiagnosticSeverity, DocumentSymbol},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageMode {
    Live,
    Degraded,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LanguageAnalysis {
    pub revision: u64,
    pub authoritative: bool,
    pub diagnostics: Vec<Diagnostic>,
    pub symbols: Vec<DocumentSymbol>,
}

pub fn encode_jsonrpc_frame(value: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"null".to_vec());
    format!("Content-Length: {}\r\n\r\n", body.len())
        .into_bytes()
        .into_iter()
        .chain(body)
        .collect()
}

pub fn decode_jsonrpc_frame(bytes: &[u8]) -> Result<(Value, usize), CoreError> {
    let header_end = bytes
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| CoreError::Validation("JSON-RPC frame header is incomplete".into()))?;
    let header = std::str::from_utf8(&bytes[..header_end])
        .map_err(|_| CoreError::Validation("JSON-RPC frame header is not UTF-8".into()))?;
    let mut content_length = None;
    for line in header.split("\r\n") {
        let Some((name, value)) = line.split_once(':') else {
            return Err(CoreError::Validation(
                "malformed JSON-RPC header line".into(),
            ));
        };
        if name.eq_ignore_ascii_case("content-length") {
            let length = value
                .trim()
                .parse::<usize>()
                .map_err(|_| CoreError::Validation("malformed JSON-RPC content length".into()))?;
            content_length = Some(length);
        } else if !name.eq_ignore_ascii_case("content-type") {
            return Err(CoreError::Validation("unexpected JSON-RPC header".into()));
        }
    }
    let content_length = content_length
        .ok_or_else(|| CoreError::Validation("missing JSON-RPC content length".into()))?;
    let body_start = header_end + 4;
    let frame_end = body_start + content_length;
    if bytes.len() < frame_end {
        return Err(CoreError::Validation(
            "JSON-RPC frame body is incomplete".into(),
        ));
    }
    let value = serde_json::from_slice(&bytes[body_start..frame_end])?;
    Ok((value, frame_end))
}

pub fn read_jsonrpc_frame(reader: &mut impl Read) -> Result<Value, CoreError> {
    let settings = runtime_config();
    let mut header = Vec::new();
    let mut byte = [0_u8; 1];
    while !header.ends_with(b"\r\n\r\n") {
        let read = reader.read(&mut byte)?;
        if read == 0 {
            return Err(CoreError::LanguageUnavailable(
                "language server closed stdio".into(),
            ));
        }
        header.push(byte[0]);
        if header.len() > settings.ide.language.jsonrpc_header_bytes {
            return Err(CoreError::Validation("JSON-RPC header is too large".into()));
        }
    }
    let header_text = std::str::from_utf8(&header[..header.len() - 4])
        .map_err(|_| CoreError::Validation("JSON-RPC frame header is not UTF-8".into()))?;
    let content_length = header_text
        .split("\r\n")
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
        .ok_or_else(|| CoreError::Validation("missing JSON-RPC content length".into()))?;
    if content_length > settings.ide.language.jsonrpc_frame_bytes {
        return Err(CoreError::Validation("JSON-RPC frame is too large".into()));
    }
    let mut body = vec![0_u8; content_length];
    reader.read_exact(&mut body)?;
    Ok(serde_json::from_slice(&body)?)
}

pub struct LspClient {
    child: Child,
    stdin: ChildStdin,
    next_id: AtomicU64,
    mode: LanguageMode,
    diagnostics: Arc<std::sync::Mutex<HashMap<String, Vec<Diagnostic>>>>,
    symbols: Arc<std::sync::Mutex<HashMap<String, Vec<DocumentSymbol>>>>,
    pending_symbols: Arc<std::sync::Mutex<HashMap<u64, String>>>,
    notifications: Arc<Mutex<Receiver<()>>>,
}

impl LspClient {
    pub fn spawn(server: &Path, workspace_root: &Path) -> Result<Self, CoreError> {
        if !server.is_file() {
            return Err(CoreError::LanguageUnavailable(format!(
                "{} does not exist",
                server.display()
            )));
        }
        let mut child = Command::new(server)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .current_dir(workspace_root)
            .spawn()?;
        let stdin = child.stdin.take().ok_or_else(|| {
            CoreError::LanguageUnavailable("language server stdin is unavailable".into())
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            CoreError::LanguageUnavailable("language server stdout is unavailable".into())
        })?;
        let diagnostics = Arc::new(std::sync::Mutex::new(HashMap::new()));
        let symbols = Arc::new(std::sync::Mutex::new(HashMap::new()));
        let pending_symbols = Arc::new(std::sync::Mutex::new(HashMap::new()));
        let diagnostics_reader = diagnostics.clone();
        let symbols_reader = symbols.clone();
        let pending_symbols_reader = pending_symbols.clone();
        let (notification_tx, notification_rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut stdout = stdout;
            while let Ok(message) = read_jsonrpc_frame(&mut stdout) {
                handle_message(
                    &message,
                    &diagnostics_reader,
                    &symbols_reader,
                    &pending_symbols_reader,
                );
                let _ = notification_tx.send(());
            }
        });
        let mut client = Self {
            child,
            stdin,
            next_id: AtomicU64::new(1),
            mode: LanguageMode::Live,
            diagnostics,
            symbols,
            pending_symbols,
            notifications: Arc::new(Mutex::new(notification_rx)),
        };
        let root_uri = file_uri(workspace_root);
        client.request(
            "initialize",
            json!({
                "processId": std::process::id(),
                "rootUri": root_uri,
                "capabilities": {
                    "textDocument": {
                        "synchronization": {"didSave": true},
                        "documentSymbol": {"hierarchicalDocumentSymbolSupport": true}
                    }
                },
                "clientInfo": {"name": "vityo", "version": env!("CARGO_PKG_VERSION")}
            }),
        )?;
        client.notify("initialized", json!({}))?;
        Ok(client)
    }

    pub fn notifications_receiver(&self) -> Arc<Mutex<Receiver<()>>> {
        self.notifications.clone()
    }

    pub fn mode(&mut self) -> LanguageMode {
        if self.mode == LanguageMode::Live && matches!(self.child.try_wait(), Ok(Some(_)) | Err(_))
        {
            self.mode = LanguageMode::Degraded;
        }
        self.mode
    }

    pub fn did_open(
        &mut self,
        uri: &str,
        language: &str,
        revision: u64,
        text: &str,
    ) -> Result<(), CoreError> {
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": language, "version": revision, "text": text}}),
        )
    }

    pub fn did_change(&mut self, uri: &str, revision: u64, text: &str) -> Result<(), CoreError> {
        self.notify(
            "textDocument/didChange",
            json!({"textDocument": {"uri": uri, "version": revision}, "contentChanges": [{"text": text}]}),
        )
    }

    pub fn did_save(&mut self, uri: &str, text: Option<&str>) -> Result<(), CoreError> {
        let mut params = json!({"textDocument": {"uri": uri}});
        if let Some(text) = text {
            params["text"] = json!(text);
        }
        self.notify("textDocument/didSave", params)
    }

    pub fn document_symbol(&mut self, uri: &str) -> Result<u64, CoreError> {
        let id = self.request(
            "textDocument/documentSymbol",
            json!({"textDocument": {"uri": uri}}),
        )?;
        if let Ok(mut pending) = self.pending_symbols.lock() {
            pending.insert(id, uri.to_owned());
        }
        Ok(id)
    }

    pub fn analysis(&self, uri: &str, revision: u64) -> LanguageAnalysis {
        let diagnostics = self
            .diagnostics
            .lock()
            .ok()
            .and_then(|value| value.get(uri).cloned())
            .unwrap_or_default();
        let symbols = self
            .symbols
            .lock()
            .ok()
            .and_then(|value| value.get(uri).cloned())
            .unwrap_or_default();
        LanguageAnalysis {
            revision,
            authoritative: self.mode == LanguageMode::Live,
            diagnostics,
            symbols,
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Result<u64, CoreError> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        self.write(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        Ok(id)
    }

    fn notify(&mut self, method: &str, params: Value) -> Result<(), CoreError> {
        self.write(json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    fn write(&mut self, value: Value) -> Result<(), CoreError> {
        let frame = encode_jsonrpc_frame(&value);
        self.stdin.write_all(&frame).map_err(|error| {
            self.mode = LanguageMode::Degraded;
            CoreError::LanguageUnavailable(error.to_string())
        })?;
        self.stdin.flush().map_err(|error| {
            self.mode = LanguageMode::Degraded;
            CoreError::LanguageUnavailable(error.to_string())
        })
    }
}

impl Drop for LspClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn file_uri(path: &Path) -> String {
    let raw = path.as_os_str().to_string_lossy();
    let mut uri = String::from("file://");
    for byte in raw.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'.' | b'_' | b'~') {
            uri.push(char::from(*byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

fn handle_message(
    message: &Value,
    diagnostics_store: &Arc<std::sync::Mutex<HashMap<String, Vec<Diagnostic>>>>,
    symbols_store: &Arc<std::sync::Mutex<HashMap<String, Vec<DocumentSymbol>>>>,
    pending_symbols: &Arc<std::sync::Mutex<HashMap<u64, String>>>,
) {
    if message.get("method").and_then(Value::as_str) == Some("textDocument/publishDiagnostics") {
        let diagnostics = message
            .get("params")
            .and_then(|params| params.get("diagnostics"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(parse_lsp_diagnostic)
            .collect::<Vec<_>>();
        if let Some(uri) = message
            .get("params")
            .and_then(|params| params.get("uri"))
            .and_then(Value::as_str)
            && let Ok(mut store) = diagnostics_store.lock()
        {
            store.insert(uri.to_owned(), diagnostics);
        }
    }
    if let Some(result) = message.get("result").and_then(Value::as_array) {
        let symbols = result
            .iter()
            .filter_map(parse_lsp_symbol)
            .collect::<Vec<_>>();
        let uri = message
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|id| pending_symbols.lock().ok()?.remove(&id));
        if let Some(uri) = uri
            && let Ok(mut store) = symbols_store.lock()
        {
            store.insert(uri, symbols);
        }
    }
}

fn parse_lsp_diagnostic(value: &Value) -> Option<Diagnostic> {
    let range = value.get("range")?;
    let start = range.get("start")?;
    let end = range.get("end")?;
    let severity = match value.get("severity").and_then(Value::as_u64).unwrap_or(3) {
        1 => DiagnosticSeverity::Error,
        2 => DiagnosticSeverity::Warning,
        _ => DiagnosticSeverity::Info,
    };
    Some(Diagnostic {
        line: start.get("line")?.as_u64()? as usize,
        column: start.get("character")?.as_u64()? as usize,
        end_column: end.get("character")?.as_u64()? as usize,
        severity,
        message: value.get("message")?.as_str()?.to_owned(),
        origin: crate::flow::AnalysisOrigin::Service,
    })
}

fn parse_lsp_symbol(value: &Value) -> Option<DocumentSymbol> {
    let name = value.get("name")?.as_str()?.to_owned();
    let range = value
        .get("range")
        .or_else(|| value.get("location")?.get("range"))?;
    Some(DocumentSymbol {
        name,
        detail: value
            .get("detail")
            .and_then(Value::as_str)
            .map(str::to_owned),
        start_line: range.get("start")?.get("line")?.as_u64()? as usize,
        end_line: range.get("end")?.get("line")?.as_u64()? as usize,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonrpc_frame_round_trips_content_length_encoding() {
        let value = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"雪":true}});
        let frame = encode_jsonrpc_frame(&value);
        let header = String::from_utf8_lossy(&frame);
        assert!(header.starts_with("Content-Length: "));
        let (decoded, consumed) = decode_jsonrpc_frame(&frame).unwrap();
        assert_eq!(decoded, value);
        assert_eq!(consumed, frame.len());
    }

    #[test]
    fn file_uri_percent_encodes_spaces_and_non_ascii() {
        let uri = file_uri(Path::new("/tmp/vityo work/雪"));
        assert_eq!(uri, "file:///tmp/vityo%20work/%E9%9B%AA");
    }

    #[test]
    fn malformed_headers_are_rejected() {
        for frame in [
            &b"Content-Length: nope\r\n\r\n{}"[..],
            &b"X-Test: 2\r\nContent-Length: 2\r\n\r\n{}"[..],
            &b"Content-Length: 2\r\n\r\n"[..],
        ] {
            assert!(decode_jsonrpc_frame(frame).is_err());
        }
    }

    #[test]
    fn stream_reader_decodes_exact_frame() {
        let value = json!({"jsonrpc":"2.0","method":"initialized","params":{}});
        let frame = encode_jsonrpc_frame(&value);
        let mut slice = &frame[..];
        assert_eq!(read_jsonrpc_frame(&mut slice).unwrap(), value);
    }
}
