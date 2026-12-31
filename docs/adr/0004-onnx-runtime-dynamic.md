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

## Nachtrag 2: Spitze beim Embedden (2026-12-07)

Zweite Messung auf dem Pi 5 nach dem Nachtrag oben: idle ≈ 10 MB, Modell geladen 457 bis 491 MB, Spitze beim Embedden eines Batches ≈ 1,09 GiB, nach dem Entladen ≈ 60 MB. Der erste Fix wirkt also (vorher 337 MB nach dem Entladen), aber die Spitze lag über `MemoryMax=600M` der Unit.

Ursache der Spitze: Die Chunks liefen als ein Batch (bis 16 Texte, bis 512 Token). Der Speicher für die Attention wächst mit Batch × Länge², dazu kommt Padding auf den längsten Text. Gegenmaßnahmen:

- Inferenz einzeln pro Text statt als Batch. Ohne Padding kostet das auf der CPU kaum Durchsatz; die Spitze bleibt wenige MB über dem geladenen Modell.
- `malloc_trim(0)` auch nach jedem Embedding-Durchlauf, nicht nur beim Entladen.
- Höchstens zwei malloc-Arenen (`mallopt(M_ARENA_MAX, 2)` beim Start), damit freier Speicher nicht in vielen Thread-Arenen liegen bleibt.
- Laden und Entladen loggen zusätzlich `rss_anon` und `rss_file`. Der dateibasierte Teil (gemappte ONNX-Runtime) ist teilbar und verdrängbar; die Aufteilung zeigt, was vom Budget idle < 50 MB wirklich belegt ist.
- Unit: `MemoryHigh=700M`, `MemoryMax=900M` statt 600M, als Puffer für geladenes Modell, Inferenz und Page-Cache.

Offen: Das geladene Modell liegt mit ≈ 490 MB über dem Ziel < 300 MB (Spec §6). Nächste Kandidaten nach der neuen Messung mit Aufteilung: Speicher des Tokenizers (250k-Vokabular), Kopien der Gewichte bei der Graph-Optimierung, und der Kindprozess aus dem ersten Nachtrag.

## Nachtrag 3: Nie entladen als Option (2026-12-07)

Nach Nachtrag 2 liegt die Spitze beim Embedden auf dem Pi 5 bei ≈ 443 MB, geladen ≈ 436 MB (≈ 408 MB anonym). Der Projektinhaber findet das auch dauerhaft in Ordnung (Pi 5 mit 8 GB, sonst nur n8n, Runner und Tunnel). Deshalb: `unload_after_idle_secs = 0` heißt „nie entladen“, `preload = true` lädt das Modell beim Start im Hintergrund. Der Standard für generisches Self-Hosting bleibt 600 s und lazy. Das Budget idle < 50 MB gilt für den Betrieb ohne geladenes Modell.
