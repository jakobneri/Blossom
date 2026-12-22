-- Signatur und erste Doku-Zeile je Code-Symbol (S1b), für die Code-Suche.
ALTER TABLE code_node ADD COLUMN signature TEXT;
ALTER TABLE code_node ADD COLUMN doc TEXT;
