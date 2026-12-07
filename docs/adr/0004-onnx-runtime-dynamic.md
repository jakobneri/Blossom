# 0004: ONNX Runtime zur Laufzeit laden, Modell außerhalb des Binarys

- Status: angenommen
- Datum: 2026-12-07

## Kontext

Spec §5/§6 sieht einen ONNX-Embedder (`ort`, multilingual-e5-small int8) im Binary vor. `ort` lädt beim Bauen standardmäßig vorgebaute ONNX-Runtime-Bibliotheken herunter und linkt sie statisch. Das macht den Build abhängig von einem Download-CDN (in der Cloud-Entwicklungsumgebung gesperrt, in CI und auf dem Pi zusätzliche Fehlerquelle), vergrößert das Binary um rund 20 MB und erschwert Cross-Builds. Das Modell selbst (~120 MB) gehört ohnehin nicht ins Binary.

## Entscheidung

- `ort` mit Feature `load-dynamic`: `blossomd` lädt `libonnxruntime.so` erst, wenn das Modell zum ersten Mal gebraucht wird (lazy, Spec §6). Pfad über `embed.onnxruntime`, Default `<model_dir>/libonnxruntime.so`.
- Modell (`model.onnx`, `tokenizer.json`) und Runtime holt `deploy/embed/fetch-model.sh` einmalig nach `embed.model_dir` (HuggingFace, GitHub-Release von ONNX Runtime, passend zur Architektur).
- Ohne `embed.model_dir` oder wenn Laden scheitert, läuft Blossom mit Volltextsuche weiter (`/health`: `embed_model`).
- Tokenizer: `tokenizers` 0.22 ohne Default-Features (kein Oniguruma, kein Download-Client).

## Konsequenzen

- Build ohne Netzzugriff auf Fremd-CDNs, Binary wächst nur um Glue-Code (9,6 → 12,5 MB inkl. Tokenizer und sqlite-vec).
- Ein zusätzlicher, einmaliger Deploy-Schritt; Runtime-Updates unabhängig vom Binary.
- Die Session wird nach Leerlauf entladen; die geladene Runtime-Bibliothek bleibt im Prozess (wenige MB).
- Spec §5 und §16 angepasst.

## Nachtrag: Speicher nach dem Entladen (2026-12-07)

Messung auf dem Pi 5: vor dem Laden ≈ 8 MB RSS, nach dem Entladen ≈ 337 MB. Die Session war frei, aber glibc behielt die freien Blöcke in den malloc-Arenen der ORT-Threads, und die CPU-Arena der ONNX Runtime hortet Puffer bis zum Ende der Session. Gegenmaßnahmen:

- Session ohne CPU-Arena (`DisableCpuMemArena`), ohne Prepacking (sonst zweite Kopie der Gewichte) und ohne Spinning der Worker-Threads.
- Nach dem Entladen `malloc_trim(0)` (nur glibc; einziger weiterer `unsafe`-Block, in `blossom-embed`).
- Laden und Entladen loggen den RSS, damit die Wirkung im Betrieb sichtbar bleibt.

Reicht das nicht (Ziel: nach dem Entladen nahe am Ausgangswert, Budget idle < 50 MB), ist der nächste Schritt ein kurzlebiger Kindprozess für Embeddings, der beim Entladen endet. Das bricht „ein Prozess“ (D3) nur zeitweise und braucht ein eigenes ADR.
