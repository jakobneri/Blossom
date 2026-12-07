-- Vektoren der Chunks (multilingual-e5-small, 384 Dim., int8). rowid = chunk.id.
-- Berechnet asynchron vom Embedding-Worker; fehlende Zeilen = noch nicht berechnet.
CREATE VIRTUAL TABLE chunk_vec USING vec0 (embedding int8[384]);

-- Geänderter oder gelöschter Chunk-Text macht den Vektor ungültig.
CREATE TRIGGER chunk_vec_ad AFTER DELETE ON chunk BEGIN
    DELETE FROM chunk_vec WHERE rowid = old.id;
END;
CREATE TRIGGER chunk_vec_au AFTER UPDATE OF text ON chunk BEGIN
    DELETE FROM chunk_vec WHERE rowid = old.id;
END;
