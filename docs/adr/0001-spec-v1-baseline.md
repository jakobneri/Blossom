# 0001: Grundentscheidungen aus Spec v1.0

- Status: angenommen
- Datum: 2026-12-07

## Kontext

Vor dem ersten Code wurden Zweck, Architektur, Hosting, Storage, Auth und Clients mit dem Projektinhaber abgestimmt.

## Entscheidung

Es gelten die Entscheidungen D1 bis D15 aus [spec.md §2](../spec.md): ein Rust-Binary auf einem Pi 5 hinter Cloudflare Tunnel (durch [0002](0002-self-hosted.md) auf beliebige Hardware erweitert), SQLite mit FTS5 und `sqlite-vec`, MCP und REST über eine gemeinsame Service-Schicht, eigener OAuth-2.1-Server mit Google-Login, kein LLM im Server nötig.

## Konsequenzen

Spätere Abweichungen werden als neues ADR festgehalten und in der Spec nachgezogen.
