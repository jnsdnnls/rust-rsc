//! Serialization to React's Flight wire format.
//!
//! The output matches what React's own server (`react-server-dom-webpack`,
//! React 19, production mode) produces, so React's official client decodes it
//! unchanged. Format summary:
//!
//! * The response is a list of rows `ID:PAYLOAD\n`, where `ID` is hexadecimal.
//! * Row `0` is the root model.
//! * An element is `["$", type, key, props]`.
//! * `I[id, chunks, export]` rows import client components; they are referenced as `"$L<row>"`.
//! * `"$Sreact.suspense"` rows define the Suspense symbol, referenced as `"$<row>"`.
//! * Content that is not ready yet is a lazy reference `"$L<row>"`; the row follows later.
//! * `E{...}` rows carry errors for lazy content.
//! * Strings starting with `$` are escaped as `$$`.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::node::{
    ClientReference, Element, ElementType, LazyFuture, LazyState, Node, RenderError,
};
use crate::render::{Encoder, RenderOptions};
use crate::value::Value;

/// The MIME type of a Flight response.
pub const CONTENT_TYPE: &str = "text/x-component";

/// Writes Flight rows. Serializing a node takes the futures out of its lazy
/// parts (see [`FlightWriter::take_pending`]) and leaves their row ids in the
/// tree, so the HTML renderer can walk the same tree afterwards.
pub(crate) struct FlightWriter {
    options: RenderOptions,
    next_id: u32,
    imports: HashMap<ClientReference, u32>,
    suspense_symbol: Option<u32>,
    /// Rows that must be written before the row currently being serialized.
    head: String,
    pending: Vec<(u32, LazyFuture)>,
}

impl FlightWriter {
    pub(crate) fn new(options: RenderOptions) -> Self {
        Self {
            options,
            next_id: 1,
            imports: HashMap::new(),
            suspense_symbol: None,
            head: String::new(),
            pending: Vec::new(),
        }
    }

    pub(crate) fn options(&self) -> &RenderOptions {
        &self.options
    }

    pub(crate) fn take_pending(&mut self) -> Vec<(u32, LazyFuture)> {
        std::mem::take(&mut self.pending)
    }

    fn alloc(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Serialize a model row, preceded by any import/symbol rows it needs.
    pub(crate) fn row(&mut self, id: u32, node: &mut Node) -> String {
        let mut body = String::new();
        self.write_node(&mut body, node, VALIDATED);
        let mut out = std::mem::take(&mut self.head);
        let _ = write!(out, "{id:x}:");
        out.push_str(&body);
        out.push('\n');
        out
    }

    /// The digest the browser receives for `error`: the error's own digest,
    /// else the one from the `on_error` hook, else a hash of the message.
    /// Calls the hook, so call it once per error.
    pub(crate) fn digest(&self, error: &RenderError) -> String {
        let hook_digest = self.options.on_error.as_ref().and_then(|hook| hook(error));
        error
            .digest
            .clone()
            .or(hook_digest)
            .unwrap_or_else(|| default_digest(&error.message))
    }

    pub(crate) fn error_row(&mut self, id: u32, error: &RenderError, digest: &str) -> String {
        let message = if self.options.dev {
            error.message.as_str()
        } else {
            ""
        };
        // `name`, `message`, `stack` and `env` keep React's development client
        // happy; the production client only reads `digest`.
        let mut out = String::new();
        let _ = write!(out, "{id:x}:E{{\"digest\":");
        write_json_string(&mut out, digest);
        out.push_str(",\"name\":\"Error\",\"message\":");
        write_json_string(&mut out, message);
        out.push_str(",\"stack\":[],\"env\":\"Server\"}\n");
        out
    }

    /// `validated` is React's dev-only flag on an element: `1` when it was
    /// passed as a fixed child (no key needed), `0` when it is an item of a
    /// dynamic list (React warns if it has no key).
    fn write_node(&mut self, out: &mut String, node: &mut Node, validated: u8) {
        match node {
            Node::Empty => out.push_str("null"),
            Node::Text(text) => write_flight_string(out, text),
            Node::Number(n) => write_number(out, *n),
            Node::Fragment(children) => self.write_array(out, children, VALIDATED),
            Node::List(items) => self.write_array(out, items, IN_LIST),
            Node::Element(element) => self.write_element(out, element, validated),
            Node::Suspense(boundary) => {
                let symbol = self.suspense_symbol();
                out.push_str("[\"$\",");
                let _ = write!(out, "\"${symbol:x}\",");
                write_key(out, boundary.key.as_deref());
                out.push_str(",{\"fallback\":");
                self.write_node(out, &mut boundary.fallback, VALIDATED);
                out.push_str(",\"children\":");
                self.write_node(out, &mut boundary.content, VALIDATED);
                out.push('}');
                self.write_dev_fields(out, validated);
                out.push(']');
            }
            Node::Lazy(lazy) => {
                let id = match std::mem::replace(&mut lazy.0, LazyState::Scheduled(0)) {
                    LazyState::Future(future) => {
                        let id = self.alloc();
                        self.pending.push((id, future));
                        id
                    }
                    LazyState::Scheduled(id) => id,
                };
                lazy.0 = LazyState::Scheduled(id);
                let _ = write!(out, "\"$L{id:x}\"");
            }
        }
    }

    fn write_array(&mut self, out: &mut String, nodes: &mut [Node], validated: u8) {
        out.push('[');
        for (i, node) in nodes.iter_mut().enumerate() {
            if i > 0 {
                out.push(',');
            }
            self.write_node(out, node, validated);
        }
        out.push(']');
    }

    /// In dev mode, elements carry `owner`, `stack` and `validated` like the
    /// output of React's development server, so React's development client
    /// doesn't warn about missing keys on fixed children.
    fn write_dev_fields(&self, out: &mut String, validated: u8) {
        if self.options.dev {
            let _ = write!(out, ",null,null,{validated}");
        }
    }

    fn write_element(&mut self, out: &mut String, element: &mut Element, validated: u8) {
        out.push_str("[\"$\",");
        match &element.kind {
            ElementType::Host(tag) => write_flight_string(out, tag),
            ElementType::Client(reference) => {
                let id = self.import(reference);
                let _ = write!(out, "\"$L{id:x}\"");
            }
        }
        out.push(',');
        write_key(out, element.key.as_deref());
        out.push_str(",{");
        let mut first = true;
        let has_children = !element.children.is_empty();
        for (name, value) in element.props.iter_mut() {
            if has_children && name == "children" {
                continue;
            }
            if !first {
                out.push(',');
            }
            first = false;
            write_json_string(out, name);
            out.push(':');
            self.write_value(out, value);
        }
        if has_children {
            if !first {
                out.push(',');
            }
            out.push_str("\"children\":");
            match element.children.as_mut_slice() {
                [only] => self.write_node(out, only, VALIDATED),
                children => self.write_array(out, children, VALIDATED),
            }
        }
        out.push('}');
        self.write_dev_fields(out, validated);
        out.push(']');
    }

    fn write_value(&mut self, out: &mut String, value: &mut Value) {
        match value {
            Value::Null => out.push_str("null"),
            Value::Undefined => out.push_str("\"$undefined\""),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Int(i) => {
                let _ = write!(out, "{i}");
            }
            Value::Float(f) => write_number(out, *f),
            Value::String(s) => write_flight_string(out, s),
            Value::Array(items) => {
                out.push('[');
                for (i, item) in items.iter_mut().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    self.write_value(out, item);
                }
                out.push(']');
            }
            Value::Object(props) => {
                out.push('{');
                for (i, (name, value)) in props.iter_mut().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_json_string(out, name);
                    out.push(':');
                    self.write_value(out, value);
                }
                out.push('}');
            }
            Value::Node(node) => self.write_node(out, node, VALIDATED),
        }
    }

    fn import(&mut self, reference: &ClientReference) -> u32 {
        if let Some(&id) = self.imports.get(reference) {
            return id;
        }
        let id = self.alloc();
        // The trailing `1` marks the module as async: the browser loads it
        // through a promise, which allows lazy `import()` of client components.
        let _ = write!(self.head, "{id:x}:I[");
        write_json_string(&mut self.head, &reference.id);
        self.head.push_str(",[],");
        write_json_string(&mut self.head, &reference.export);
        self.head.push_str(",1]\n");
        self.imports.insert(reference.clone(), id);
        id
    }

    fn suspense_symbol(&mut self) -> u32 {
        if let Some(id) = self.suspense_symbol {
            return id;
        }
        let id = self.alloc();
        let _ = writeln!(self.head, "{id:x}:\"$Sreact.suspense\"");
        self.suspense_symbol = Some(id);
        id
    }
}

/// Encodes a render as a plain Flight response.
pub(crate) struct FlightEncoder(pub(crate) FlightWriter);

impl Encoder for FlightEncoder {
    fn start(&mut self, mut root: Node) -> String {
        self.0.row(0, &mut root)
    }

    fn resolve(&mut self, id: u32, result: Result<Node, RenderError>) -> String {
        match result {
            Ok(mut node) => self.0.row(id, &mut node),
            Err(error) => {
                let digest = self.0.digest(&error);
                self.0.error_row(id, &error, &digest)
            }
        }
    }

    fn finish(&mut self) -> String {
        String::new()
    }

    fn take_pending(&mut self) -> Vec<(u32, LazyFuture)> {
        self.0.take_pending()
    }
}

const VALIDATED: u8 = 1;
const IN_LIST: u8 = 0;

fn write_key(out: &mut String, key: Option<&str>) {
    match key {
        Some(key) => write_json_string(out, key),
        None => out.push_str("null"),
    }
}

/// A string as Flight expects it: JSON, with a leading `$` escaped as `$$`.
fn write_flight_string(out: &mut String, value: &str) {
    if value.starts_with('$') {
        let mut escaped = String::with_capacity(value.len() + 1);
        escaped.push('$');
        escaped.push_str(value);
        write_json_string(out, &escaped);
    } else {
        write_json_string(out, value);
    }
}

pub(crate) fn write_json_string(out: &mut String, value: &str) {
    out.push_str(&serde_json::to_string(value).expect("strings always serialize"));
}

fn write_number(out: &mut String, n: f64) {
    if n.is_nan() {
        out.push_str("\"$NaN\"");
    } else if n.is_infinite() {
        out.push_str(if n > 0.0 {
            "\"$Infinity\""
        } else {
            "\"$-Infinity\""
        });
    } else if n == 0.0 && n.is_sign_negative() {
        out.push_str("\"$-0\"");
    } else if n.fract() == 0.0 && n.abs() < 1e15 {
        let _ = write!(out, "{}", n as i64);
    } else {
        out.push_str(&serde_json::to_string(&n).expect("finite floats serialize"));
    }
}

/// A short, stable id for an error message, so a browser-side digest can be
/// matched with server logs without leaking the message.
fn default_digest(message: &str) -> String {
    // FNV-1a, 32-bit: tiny, stable across Rust versions and platforms.
    let mut hash: u32 = 0x811c_9dc5;
    for byte in message.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}
