//! Embedder-Trait, ONNX-Implementierung, Modell-Lifecycle (lazy laden, nach Leerlauf entladen).
//!
//! Vektoren sind L2-normiert (Länge 1) und werden für die Datenbank auf int8 quantisiert
//! ([`quantize`]). Die ONNX Runtime wird zur Laufzeit aus einer Bibliothek geladen
//! (`libonnxruntime.so`), nicht gelinkt: das Binary bleibt klein und baut überall (ADR 0004).

mod model;
mod onnx;

use std::fmt;

pub use model::{EmbedModel, ModelEvent, ModelState};
pub use onnx::{OnnxConfig, OnnxEmbedder};

/// Dimension der Vektoren (multilingual-e5-small).
pub const DIM: usize = 384;

/// e5-Modelle unterscheiden Suchanfragen und Dokumente über ein Präfix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Query,
    Passage,
}

#[derive(Debug, thiserror::Error)]
pub enum EmbedError {
    #[error("embedding model unavailable: {0}")]
    Unavailable(String),
    #[error("embedding failed: {0}")]
    Inference(String),
}

/// Berechnet normierte Vektoren. Implementierungen sind synchron und CPU-gebunden;
/// Aufrufer aus async-Code nutzen `spawn_blocking`.
pub trait Embedder: Send {
    fn embed(&mut self, texts: &[&str], kind: Kind) -> Result<Vec<Vec<f32>>, EmbedError>;
}

impl fmt::Debug for dyn Embedder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Embedder")
    }
}

/// Normierter f32-Vektor → int8 (×127). Verliert kaum Genauigkeit, braucht ein Viertel
/// des Platzes.
pub fn quantize(v: &[f32]) -> Vec<i8> {
    v.iter()
        .map(|x| (x * 127.0).round().clamp(-127.0, 127.0) as i8)
        .collect()
}

/// Kosinus-Ähnlichkeit aus der L2-Distanz zweier quantisierter, normierter Vektoren.
pub fn similarity_from_l2(distance: f64) -> f64 {
    1.0 - distance * distance / (2.0 * 127.0 * 127.0)
}

pub(crate) fn normalize(v: &mut [f32]) {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        v.iter_mut().for_each(|x| *x /= norm);
    }
}

/// Deterministischer Ersatz für Tests: Wörter werden auf Dimensionen gehasht (Bag of
/// Words). Ähnliche Texte bekommen ähnliche Vektoren, ohne Modell.
#[derive(Debug, Default)]
pub struct HashEmbedder;

impl Embedder for HashEmbedder {
    fn embed(&mut self, texts: &[&str], _kind: Kind) -> Result<Vec<Vec<f32>>, EmbedError> {
        Ok(texts
            .iter()
            .map(|t| {
                let mut v = vec![0f32; DIM];
                for w in t
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|w| w.len() > 2)
                {
                    let h = w
                        .to_lowercase()
                        .bytes()
                        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
                            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
                        });
                    v[(h % DIM as u64) as usize] += 1.0;
                }
                normalize(&mut v);
                v
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantized_l2_maps_to_cosine() {
        let mut e = HashEmbedder;
        let v = e
            .embed(
                &["tomaten basilikum garten", "tomaten garten"],
                Kind::Passage,
            )
            .unwrap();
        let cos: f32 = v[0].iter().zip(&v[1]).map(|(a, b)| a * b).sum();
        let (a, b) = (quantize(&v[0]), quantize(&v[1]));
        let d = a
            .iter()
            .zip(&b)
            .map(|(x, y)| f64::from(i16::from(*x) - i16::from(*y)).powi(2))
            .sum::<f64>()
            .sqrt();
        assert!((similarity_from_l2(d) - f64::from(cos)).abs() < 0.02);
        assert!(similarity_from_l2(0.0) > 0.999);
    }
}

/// Gibt freigegebenen Heap-Speicher ans System zurück (glibc). Nach dem Entladen des
/// Modells bleiben sonst Hunderte MB in den malloc-Arenen der Worker-Threads liegen.
pub fn release_memory() {
    // In Tests trimmen andere Tests (Modell-Entladen) sonst mitten in einer Messung.
    #[cfg(test)]
    let _guard = memory_tests::TRIM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    trim_heap();
}

fn trim_heap() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim (glibc) hat keine Vorbedingungen; es gibt nur freie Seiten zurück.
    #[allow(unsafe_code)]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        unsafe {
            malloc_trim(0);
        }
    }
}

/// Begrenzt die Zahl der malloc-Arenen (glibc). Standard sind 8 pro CPU-Kern; jede
/// Arena eines Threads, der einmal embedded hat, hält freigegebenen Speicher fest. Zwei
/// reichen für einen Server mit wenig Parallelität. Früh im Start aufrufen.
pub fn tune_allocator() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: mallopt (glibc) ändert nur einen Parameter des Allocators; vor dem Start
    // weiterer Threads aufgerufen, M_ARENA_MAX = -8.
    #[allow(unsafe_code)]
    {
        unsafe extern "C" {
            fn mallopt(param: i32, value: i32) -> i32;
        }
        const M_ARENA_MAX: i32 = -8;
        unsafe {
            mallopt(M_ARENA_MAX, 2);
        }
    }
}

/// Anonymer und dateibasierter Anteil des RSS (`RssAnon`, `RssFile`), in Bytes. Der
/// dateibasierte Teil (gemappte Bibliotheken wie die ONNX-Runtime) ist teilbar und
/// verdrängbar; das eigentliche Budget betrifft den anonymen Teil.
pub fn rss_split() -> Option<(u64, u64)> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    Some((
        parse_kib(&status, "RssAnon:")?,
        parse_kib(&status, "RssFile:")?,
    ))
}

fn parse_kib(status: &str, key: &str) -> Option<u64> {
    let line = status.lines().find(|l| l.starts_with(key))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

/// RSS des Prozesses aus `VmRSS` in `/proc/self/status`. Bewusst nicht `statm`: dessen
/// Einheit ist die Seitengröße, und die ist je nach Kernel 4 KiB oder 16 KiB (Pi 5).
pub fn rss_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    parse_vm_rss(&status)
}

fn parse_vm_rss(status: &str) -> Option<u64> {
    parse_kib(status, "VmRSS:")
}

#[cfg(test)]
mod memory_tests {
    use super::*;

    /// Serialisiert `release_memory` mit dem RSS-Test; Tests laufen parallel im selben
    /// Prozess, und ein fremdes Trimmen verfälscht dessen Vorher-Wert.
    pub(super) static TRIM_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn parses_vm_rss() {
        let status = "Name:\tblossomd\nVmPeak:\t  20000 kB\nVmRSS:\t    8120 kB\nThreads:\t3\n";
        assert_eq!(parse_vm_rss(status), Some(8120 * 1024));
        assert_eq!(parse_vm_rss("Name:\tx\n"), None);
        assert_eq!(
            parse_kib("RssAnon:\t  512 kB\n", "RssAnon:"),
            Some(512 * 1024)
        );
    }

    /// Freie Blöcke mitten im Heap (ein späterer Block hält das Heap-Ende fest, wie bei
    /// der ONNX Runtime) gibt glibc von selbst nicht zurück, `release_memory` schon.
    #[test]
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    #[allow(unsafe_code)]
    fn release_memory_returns_heap() {
        let _guard = TRIM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Viele kleine Blöcke (< mmap-Schwelle), damit sie im Heap landen; dazwischen
        // kleine Blöcke, die bleiben und jede Heap-Region festhalten.
        // Automatisches Zurückgeben beim free() abschalten, damit nur `trim_heap` zählt
        // (Schwelle und Verhalten hängen sonst von Umgebung und Thread-Arena ab).
        unsafe extern "C" {
            fn mallopt(param: i32, value: i32) -> i32;
        }
        const M_TRIM_THRESHOLD: i32 = -1;
        const M_MMAP_THRESHOLD: i32 = -3;
        // SAFETY: mallopt ändert nur Allocator-Parameter.
        unsafe {
            mallopt(M_TRIM_THRESHOLD, i32::MAX);
            mallopt(M_MMAP_THRESHOLD, 1 << 20);
        }
        let base = rss_bytes().unwrap();
        let mut pins = Vec::new();
        let mut blocks = Vec::new();
        for i in 0..40_000u32 {
            blocks.push(vec![(i % 251) as u8 + 1; 4000]);
            // Pins so groß, dass sie nicht aus Resten früherer Tests (tcache, Fastbins,
            // kleine Bins der wiederverwendeten Arena) kommen, sondern zwischen den
            // Blöcken liegen. Sonst löscht glibc ganze leere Heaps schon beim Freigeben.
            if i % 100 == 0 {
                pins.push(std::hint::black_box(vec![1u8; 20_000]));
            }
        }
        let peak = rss_bytes().unwrap();
        drop(std::hint::black_box(blocks));
        let held = rss_bytes().unwrap();
        trim_heap();
        let after = rss_bytes().unwrap();
        eprintln!("rss base {base} peak {peak} held {held} after {after}");
        if true {
            for f in [
                "/sys/kernel/mm/transparent_hugepage/enabled",
                "/proc/self/smaps_rollup",
                "/proc/self/status",
            ] {
                eprintln!("DIAG {f}: {:?}", std::fs::read_to_string(f));
            }
            eprintln!(
                "DIAG env {:?}",
                std::env::vars()
                    .filter(|(k, _)| k.contains("MALLOC"))
                    .collect::<Vec<_>>()
            );
            eprintln!("DIAG cpus {:?}", std::thread::available_parallelism());
        }
        assert!(
            held - after > 40 << 20,
            "trim freed too little: {held} -> {after}"
        );
        drop(pins);
    }
}
