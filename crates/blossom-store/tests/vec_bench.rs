//! Benchmark für sqlite-vec (Spec §17 M3): `cargo test -p blossom-store --release
//! --test vec_bench -- --ignored --nocapture`. Misst KNN über N int8-Vektoren.

use std::time::Instant;

use blossom_domain::{Id, NodeKind};
use blossom_store::Store;

fn rand_vec(seed: &mut u64) -> Vec<i8> {
    (0..384)
        .map(|_| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            ((*seed % 255) as i16 - 127) as i8
        })
        .collect()
}

#[test]
#[ignore = "benchmark, run explicitly"]
fn knn_100k() {
    let n: usize = std::env::var("BENCH_N")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100_000);
    let dir = std::env::temp_dir().join(format!("blossom-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::open(&dir.join("b.db")).unwrap();
    let owner = Id::new();
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let t = Instant::now();
    store
        .write(|repo| {
            repo.insert_user(owner, "bench@example.com", "admin", 0)?;
            for chunk in 0..n / 4 {
                let id = Id::new();
                let chunks: Vec<(String, [u8; 32])> = (0..4)
                    .map(|i| (format!("chunk {chunk} {i}"), [i as u8; 32]))
                    .collect();
                repo.replace_chunks(owner, NodeKind::Note, id, &chunks)?;
            }
            let pending = repo.pending_chunks(u32::MAX)?;
            let rows: Vec<(i64, Vec<u8>, Vec<i8>)> = pending
                .into_iter()
                .map(|p| (p.chunk_id, p.content_hash, rand_vec(&mut seed)))
                .collect();
            let refs: Vec<(i64, &[u8], Vec<i8>)> = rows
                .iter()
                .map(|(c, h, v)| (*c, h.as_slice(), v.clone()))
                .collect();
            repo.insert_vectors(&refs)?;
            Ok::<_, blossom_store::StoreError>(())
        })
        .unwrap();
    eprintln!("insert {n} vectors: {:?}", t.elapsed());

    let mut times = Vec::new();
    for _ in 0..30 {
        let q = rand_vec(&mut seed);
        let t = Instant::now();
        let hits = store
            .read(|repo| repo.nearest_chunks(owner, &q, 50))
            .unwrap();
        times.push(t.elapsed());
        assert_eq!(hits.len(), 50);
    }
    times.sort();
    eprintln!(
        "knn k=50 over {n}: p50 {:?}, p95 {:?}",
        times[times.len() / 2],
        times[times.len() * 95 / 100]
    );
    let _ = std::fs::remove_dir_all(&dir);
}
