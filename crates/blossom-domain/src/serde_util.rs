use serde::{Deserialize, Deserializer};

/// Für Patches: fehlendes Feld → `None`, `null` → `Some(None)`, Wert → `Some(Some(v))`.
/// Zusammen mit `#[serde(default)]` verwenden.
pub(crate) fn double_option<'de, T, D>(de: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(de).map(Some)
}
