//! multilingual-e5-small als ONNX-Modell. Erwartete Dateien in `model_dir`:
//! `model.onnx` (z. B. die int8-Variante) und `tokenizer.json`.

use std::{
    borrow::Cow,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use ort::{
    environment::Environment,
    ep,
    session::{Session, SessionInputValue},
    value::Tensor,
};
use tokenizers::{PaddingParams, Tokenizer, TruncationParams};

use crate::{DIM, EmbedError, Embedder, Kind, normalize};

#[derive(Debug, Clone)]
pub struct OnnxConfig {
    pub model_dir: PathBuf,
    /// Pfad zu `libonnxruntime.so`.
    pub runtime_lib: PathBuf,
    /// Threads für eine Inferenz. Klein halten, der Server macht noch anderes.
    pub threads: usize,
    /// Längere Texte werden abgeschnitten (e5: max. 512).
    pub max_tokens: usize,
}

/// Die Runtime wird einmal pro Prozess geladen; nur die Session wird entladen.
static ENV: OnceLock<Result<Environment, String>> = OnceLock::new();

fn environment(lib: &Path) -> Result<Environment, EmbedError> {
    ENV.get_or_init(|| {
        ort::init_from(lib)
            .map_err(|e| format!("loading {}: {e}", lib.display()))?
            .with_name("blossom")
            .build()
            .map_err(|e| e.to_string())
    })
    .clone()
    .map_err(EmbedError::Unavailable)
}

pub struct OnnxEmbedder {
    session: Session,
    tokenizer: Tokenizer,
    token_type_ids: bool,
}

impl OnnxEmbedder {
    pub fn load(cfg: &OnnxConfig) -> Result<Self, EmbedError> {
        let unavailable = |e: &dyn std::fmt::Display| EmbedError::Unavailable(e.to_string());
        let model = cfg.model_dir.join("model.onnx");
        let tok = cfg.model_dir.join("tokenizer.json");
        for f in [&model, &tok, &cfg.runtime_lib] {
            if !f.exists() {
                return Err(EmbedError::Unavailable(format!(
                    "{} missing (see deploy/embed/fetch-model.sh)",
                    f.display()
                )));
            }
        }
        let env = environment(&cfg.runtime_lib)?;
        let session = Session::builder(&env)
            .map_err(|e| unavailable(&e))?
            .with_intra_threads(cfg.threads.max(1))
            .map_err(|e| unavailable(&e))?
            .with_inter_threads(1)
            .map_err(|e| unavailable(&e))?
            // Kein Speicher-Muster vorhalten: weniger RAM bei wechselnden Längen.
            .with_memory_pattern(false)
            .map_err(|e| unavailable(&e))?
            // Ohne Arena gibt ORT Puffer nach jedem Lauf frei, statt sie bis zum Entladen
            // zu horten (ADR 0004: RAM nach dem Entladen wieder nahe am Ausgangswert).
            .with_execution_providers([ep::CPU::default().with_arena_allocator(false).build()])
            .map_err(|e| unavailable(&e))?
            // Vorgepackte Gewichte wären eine zweite Kopie des Modells im RAM.
            .with_prepacking(false)
            .map_err(|e| unavailable(&e))?
            // Worker-Threads nicht aktiv warten lassen: CPU im Leerlauf ≈ 0 %.
            .with_intra_op_spinning(false)
            .map_err(|e| unavailable(&e))?
            .commit_from_file(&model)
            .map_err(|e| unavailable(&e))?;
        let token_type_ids = session
            .inputs()
            .iter()
            .any(|i| i.name() == "token_type_ids");

        let mut tokenizer = Tokenizer::from_file(&tok).map_err(|e| unavailable(&e))?;
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: cfg.max_tokens,
                ..TruncationParams::default()
            }))
            .map_err(|e| unavailable(&e))?;
        tokenizer.with_padding(Some(PaddingParams::default()));
        Ok(Self {
            session,
            tokenizer,
            token_type_ids,
        })
    }
}

impl Embedder for OnnxEmbedder {
    /// Texte einzeln rechnen statt als Batch: Der Speicher für die Attention wächst mit
    /// Batch × Länge², ein Batch aus 16 langen Chunks brauchte auf dem Pi ≈ 1 GiB Spitze.
    /// Einzeln bleibt die Spitze bei wenigen MB über dem geladenen Modell, und es gibt
    /// kein Padding; auf der CPU kostet das kaum Durchsatz (ADR 0004, Nachtrag).
    fn embed(&mut self, texts: &[&str], kind: Kind) -> Result<Vec<Vec<f32>>, EmbedError> {
        texts.iter().map(|t| self.embed_one(t, kind)).collect()
    }
}

impl OnnxEmbedder {
    fn embed_one(&mut self, text: &str, kind: Kind) -> Result<Vec<f32>, EmbedError> {
        let texts = [text];
        let fail = |e: &dyn std::fmt::Display| EmbedError::Inference(e.to_string());
        let prefix = match kind {
            Kind::Query => "query: ",
            Kind::Passage => "passage: ",
        };
        let inputs: Vec<String> = texts.iter().map(|t| format!("{prefix}{t}")).collect();
        let enc = self
            .tokenizer
            .encode_batch(inputs, true)
            .map_err(|e| fail(&e))?;
        let batch = enc.len();
        let seq = enc.first().map_or(0, |e| e.len());
        let mut ids = Vec::with_capacity(batch * seq);
        let mut mask = Vec::with_capacity(batch * seq);
        for e in &enc {
            ids.extend(e.get_ids().iter().map(|&x| i64::from(x)));
            mask.extend(e.get_attention_mask().iter().map(|&x| i64::from(x)));
        }
        let shape = [batch, seq];
        let tensor = |v: Vec<i64>| Tensor::from_array((shape, v)).map_err(|e| fail(&e));
        let mut feed: Vec<(Cow<'_, str>, SessionInputValue<'_>)> = vec![
            ("input_ids".into(), tensor(ids)?.into()),
            ("attention_mask".into(), tensor(mask.clone())?.into()),
        ];
        if self.token_type_ids {
            feed.push((
                "token_type_ids".into(),
                tensor(vec![0; batch * seq])?.into(),
            ));
        }
        let outputs = self.session.run(feed).map_err(|e| fail(&e))?;
        let (out_shape, data) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| fail(&e))?;
        let dims: Vec<i64> = out_shape.iter().copied().collect();
        if dims != [batch as i64, seq as i64, DIM as i64] {
            return Err(EmbedError::Inference(format!(
                "unexpected output shape {dims:?}"
            )));
        }
        // Mean Pooling über echte Tokens, dann normieren (e5-Rezept).
        let mut result = Vec::with_capacity(batch);
        for b in 0..batch {
            let mut v = vec![0f32; DIM];
            let mut n = 0f32;
            for t in 0..seq {
                if mask[b * seq + t] == 0 {
                    continue;
                }
                n += 1.0;
                let row = &data[(b * seq + t) * DIM..(b * seq + t + 1) * DIM];
                v.iter_mut().zip(row).for_each(|(a, x)| *a += x);
            }
            if n > 0.0 {
                v.iter_mut().for_each(|a| *a /= n);
            }
            normalize(&mut v);
            result.push(v);
        }
        result
            .pop()
            .ok_or_else(|| EmbedError::Inference("empty output".into()))
    }
}
