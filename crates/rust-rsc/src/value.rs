//! Prop values and the ordered prop map.

use crate::node::Node;

/// A value that can be passed as a prop to an element or client component.
///
/// Values mirror what React Server Components can serialize: JSON-like data
/// plus `undefined`, special numbers and nested React nodes (for example a
/// `fallback` or a render prop that is itself an element).
pub enum Value {
    /// JavaScript `null`.
    Null,
    /// JavaScript `undefined`. The prop exists but has no value.
    Undefined,
    /// A boolean.
    Bool(bool),
    /// An integer. Note that JavaScript numbers are only exact up to 2^53.
    Int(i64),
    /// A floating point number. `NaN`, `±Infinity` and `-0` are supported.
    Float(f64),
    /// A string.
    String(String),
    /// An array of values.
    Array(Vec<Value>),
    /// A plain object.
    Object(Props),
    /// A React node, for example `fallback` or an element passed as a prop.
    Node(Node),
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Null => write!(f, "Null"),
            Value::Undefined => write!(f, "Undefined"),
            Value::Bool(b) => write!(f, "Bool({b})"),
            Value::Int(i) => write!(f, "Int({i})"),
            Value::Float(x) => write!(f, "Float({x})"),
            Value::String(s) => write!(f, "String({s:?})"),
            Value::Array(a) => f.debug_list().entries(a).finish(),
            Value::Object(o) => o.fmt(f),
            Value::Node(n) => n.fmt(f),
        }
    }
}

/// An ordered map of props. Order is preserved in the output, like in React.
#[derive(Default)]
pub struct Props {
    entries: Vec<(String, Value)>,
}

impl std::fmt::Debug for Props {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map()
            .entries(self.entries.iter().map(|(k, v)| (k, v)))
            .finish()
    }
}

impl Props {
    /// An empty prop map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set a prop, replacing an earlier value with the same name.
    ///
    /// A leading `r#` (from raw identifiers such as `r#type` in [`props!`](crate::props))
    /// is stripped, so `r#type` becomes `type`.
    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<Value>) -> &mut Self {
        let mut key: String = key.into();
        if let Some(stripped) = key.strip_prefix("r#") {
            key = stripped.to_string();
        }
        let value = value.into();
        if let Some(slot) = self.entries.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
        } else {
            self.entries.push((key, value));
        }
        self
    }

    /// Builder-style [`insert`](Self::insert).
    pub fn with(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.insert(key, value);
        self
    }

    /// Remove a prop and return its value.
    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let index = self.entries.iter().position(|(k, _)| k == key)?;
        Some(self.entries.remove(index).1)
    }

    /// Look up a prop.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// Number of props.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// `true` when there are no props.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }

    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = (&str, &mut Value)> {
        self.entries.iter_mut().map(|(k, v)| (k.as_str(), v))
    }
}

/// Anything that can be used as the props argument of [`el`](crate::el) and friends:
/// `()` for no props, or a [`Props`] map (usually built with [`props!`](crate::props)).
pub trait IntoProps {
    /// Convert into a prop map.
    fn into_props(self) -> Props;
}

impl IntoProps for () {
    fn into_props(self) -> Props {
        Props::new()
    }
}

impl IntoProps for Props {
    fn into_props(self) -> Props {
        self
    }
}

impl<K: Into<String>, V: Into<Value>> IntoProps for Vec<(K, V)> {
    fn into_props(self) -> Props {
        let mut props = Props::new();
        for (k, v) in self {
            props.insert(k, v);
        }
        props
    }
}

// ---- conversions into Value ------------------------------------------------

impl From<()> for Value {
    fn from(_: ()) -> Self {
        Value::Null
    }
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}

macro_rules! int_value {
    ($($t:ty),*) => {$(
        impl From<$t> for Value {
            fn from(v: $t) -> Self { Value::Int(v as i64) }
        }
    )*};
}
int_value!(i8, i16, i32, i64, u8, u16, u32, isize);

impl From<u64> for Value {
    fn from(v: u64) -> Self {
        i64::try_from(v)
            .map(Value::Int)
            .unwrap_or(Value::Float(v as f64))
    }
}

impl From<usize> for Value {
    fn from(v: usize) -> Self {
        Value::from(v as u64)
    }
}

impl From<f32> for Value {
    fn from(v: f32) -> Self {
        Value::Float(v as f64)
    }
}

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::Float(v)
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::String(v.to_string())
    }
}

impl From<&String> for Value {
    fn from(v: &String) -> Self {
        Value::String(v.clone())
    }
}

impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::String(v)
    }
}

impl From<std::borrow::Cow<'_, str>> for Value {
    fn from(v: std::borrow::Cow<'_, str>) -> Self {
        Value::String(v.into_owned())
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(v: Option<T>) -> Self {
        v.map(Into::into).unwrap_or(Value::Null)
    }
}

impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(v: Vec<T>) -> Self {
        Value::Array(v.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<Value> + Clone> From<&[T]> for Value {
    fn from(v: &[T]) -> Self {
        Value::Array(v.iter().cloned().map(Into::into).collect())
    }
}

impl<T: Into<Value>, const N: usize> From<[T; N]> for Value {
    fn from(v: [T; N]) -> Self {
        Value::Array(v.into_iter().map(Into::into).collect())
    }
}

impl From<Props> for Value {
    fn from(v: Props) -> Self {
        Value::Object(v)
    }
}

impl From<Node> for Value {
    fn from(v: Node) -> Self {
        Value::Node(v)
    }
}

impl From<serde_json::Value> for Value {
    fn from(v: serde_json::Value) -> Self {
        match v {
            serde_json::Value::Null => Value::Null,
            serde_json::Value::Bool(b) => Value::Bool(b),
            serde_json::Value::Number(n) => match n.as_i64() {
                Some(i) => Value::Int(i),
                None => Value::Float(n.as_f64().unwrap_or(f64::NAN)),
            },
            serde_json::Value::String(s) => Value::String(s),
            serde_json::Value::Array(a) => Value::Array(a.into_iter().map(Into::into).collect()),
            serde_json::Value::Object(o) => {
                let mut props = Props::new();
                for (k, v) in o {
                    props.insert(k, v);
                }
                Value::Object(props)
            }
        }
    }
}

impl Value {
    /// Serialize any `serde::Serialize` type into a prop value.
    ///
    /// Handy for passing whole structs to client components:
    /// `props! { venue: Value::json(&venue) }`.
    /// Values that fail to serialize become `null`.
    pub fn json<T: serde::Serialize + ?Sized>(value: &T) -> Value {
        serde_json::to_value(value)
            .map(Value::from)
            .unwrap_or(Value::Null)
    }
}
