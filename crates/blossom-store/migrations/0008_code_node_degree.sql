-- Grad je Symbol-Knoten beim Import speichern, damit die Symbolsuche bei großen Graphen
-- ohne Unterabfragen über `code_edge` nach Grad sortieren kann (ADR 0011).

ALTER TABLE code_node ADD COLUMN degree INTEGER NOT NULL DEFAULT 0;
