#!/usr/bin/env python3
"""Parse a local Java/Kotlin/Swift/Rust repository into Graphify schema_version=1 JSON
and upload it to Blossom's `/api/v1/code-graphs` (plus optional docs notes & facts).
"""

import argparse
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

SKIP_DIRS = {".git", "build", ".gradle", "node_modules", "target", ".idea", "DerivedData"}

JAVA_KT_TYPE_RE = re.compile(
    r"^\s*(?:public|private|protected|internal|sealed|abstract|final|open|data|value|static|\s)*"
    r"\b(class|interface|enum|record|object)\s+([A-Za-z_][A-Za-z0-9_]*)",
    re.MULTILINE,
)
JAVA_KT_IMPORT_RE = re.compile(r"^\s*import\s+(?:static\s+)?([A-Za-z0-9_.]+)", re.MULTILINE)
JAVA_EXTENDS_RE = re.compile(
    r"\b(?:class|interface|record)\s+([A-Za-z_][A-Za-z0-9_]*)[^{]*?\b(?:extends|implements|:)\s+([A-Za-z0-9_<>,.\s]+)"
)
JAVA_METHOD_RE = re.compile(
    r"^\s*(?:public|protected|private|internal|override|suspend|static|final|synchronized|\s)+"
    r"(?:<[^>]+>\s+)?(?:[A-Za-z0-9_<>\[\].,?]+\s+)+([a-z_][A-Za-z0-9_]*)\s*\(",
    re.MULTILINE,
)
KT_FUN_RE = re.compile(
    r"^\s*(?:public|private|protected|internal|override|suspend|inline|infix|operator|\s)*"
    r"\bfun\s+(?:<[^>]+>\s+)?([a-zA-Z_][A-Za-z0-9_]*)\s*\(",
    re.MULTILINE,
)
METHOD_SKIP = {"if", "for", "while", "switch", "catch", "return", "throw", "new", "super", "this"}


def community_for_relpath(rel_path: str) -> int:
    parts = Path(rel_path).parts
    if "src" in parts:
        idx = parts.index("src")
        tail = parts[idx + 1 : -1]
        # Skip main/java/com/... boilerplate to get meaningful package bucket
        for marker in ("java", "kotlin"):
            if marker in tail:
                m_idx = tail.index(marker)
                tail = tail[m_idx + 1 :]
                break
        if len(tail) >= 3:
            key = "/".join(tail[:4])
        elif tail:
            key = "/".join(tail)
        else:
            key = "root"
    else:
        key = "/".join(parts[:-1]) or "root"
    return key


def parse_repository(repo_dir: Path, max_nodes: int = 3500) -> dict:
    source_files = []
    for root, dirs, files in os.walk(repo_dir):
        dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS and not d.startswith("."))
        for fname in sorted(files):
            if fname.endswith((".java", ".kt")):
                source_files.append(Path(root) / fname)

    community_ids: dict[str, int] = {}
    nodes: list[dict] = []
    edges: list[dict] = []
    class_index: dict[str, str] = {}  # simple class name -> node id
    file_texts: list[tuple[str, str, list[str]]] = []

    def get_comm(rel_path: str) -> int:
        key = community_for_relpath(rel_path)
        if key not in community_ids:
            community_ids[key] = len(community_ids)
        return community_ids[key]

    for path in source_files:
        rel = path.relative_to(repo_dir).as_posix()
        try:
            text = path.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue

        comm = get_comm(rel)
        nodes.append(
            {
                "id": rel[:500],
                "label": path.name[:200],
                "file_type": "file",
                "source_file": rel[:500],
                "community": comm,
            }
        )

        # Classes / interfaces / enums / records / objects
        declared_types: list[str] = []
        for match in JAVA_KT_TYPE_RE.finditer(text):
            kind_word, type_name = match.group(1), match.group(2)
            line_no = text.count("\n", 0, match.start()) + 1
            node_id = f"{rel}::{type_name}"[:500]
            node_kind = "struct" if kind_word == "record" else "class"
            nodes.append(
                {
                    "id": node_id,
                    "label": type_name[:200],
                    "file_type": node_kind,
                    "source_file": rel[:500],
                    "source_location": f"L{line_no}",
                    "community": comm,
                }
            )
            edges.append(
                {
                    "source": rel[:500],
                    "target": node_id,
                    "relation": "contains",
                    "confidence": "EXTRACTED",
                }
            )
            class_index.setdefault(type_name, node_id)
            declared_types.append(node_id)

        primary_owner = declared_types[0] if declared_types else rel[:500]

        # Methods (capped to keep total graph snappy and well below 5,000 view nodes)
        if len(nodes) < max_nodes:
            method_pattern = KT_FUN_RE if rel.endswith(".kt") else JAVA_METHOD_RE
            added_methods = 0
            seen_methods: set[str] = set()
            for match in method_pattern.finditer(text):
                mname = match.group(1)
                if mname in METHOD_SKIP or mname in seen_methods:
                    continue
                seen_methods.add(mname)
                line_no = text.count("\n", 0, match.start()) + 1
                m_id = f"{primary_owner}.{mname}"[:500]
                nodes.append(
                    {
                        "id": m_id,
                        "label": f"{mname}()"[:200],
                        "file_type": "method",
                        "source_file": rel[:500],
                        "source_location": f"L{line_no}",
                        "community": comm,
                    }
                )
                edges.append(
                    {
                        "source": primary_owner,
                        "target": m_id,
                        "relation": "contains",
                        "confidence": "EXTRACTED",
                    }
                )
                added_methods += 1
                if added_methods >= 5 or len(nodes) >= max_nodes:
                    break

        file_texts.append((rel, text, declared_types))

    # Resolve imports, inheritance, and cross-type references
    seen_edges: set[tuple[str, str, str]] = {
        (e["source"], e["target"], e["relation"]) for e in edges
    }

    def add_edge(src: str, dst: str, rel_name: str, confidence: str):
        if src == dst:
            return
        k = (src, dst, rel_name)
        if k in seen_edges:
            return
        seen_edges.add(k)
        edges.append(
            {
                "source": src,
                "target": dst,
                "relation": rel_name,
                "confidence": confidence,
            }
        )

    for rel, text, declared_types in file_texts:
        owner = declared_types[0] if declared_types else rel[:500]

        for imp in JAVA_KT_IMPORT_RE.finditer(text):
            fq = imp.group(1)
            simple = fq.split(".")[-1]
            target = class_index.get(simple)
            if target:
                add_edge(owner, target, "imports", "EXTRACTED")

        for ext in JAVA_EXTENDS_RE.finditer(text):
            sup_raw = ext.group(2)
            for token in re.findall(r"[A-Za-z_][A-Za-z0-9_]*", sup_raw):
                target = class_index.get(token)
                if target:
                    add_edge(owner, target, "inherits", "EXTRACTED")

        # Lightweight word scan for cross-references to known project classes
        words = set(re.findall(r"\b[A-Z][A-Za-z0-9_]{2,}\b", text))
        ref_count = 0
        for w in words:
            target = class_index.get(w)
            if target and target != owner:
                add_edge(owner, target, "references", "INFERRED")
                ref_count += 1
                if ref_count >= 12:
                    break

    commit = ""
    try:
        commit = subprocess.check_output(
            ["git", "-C", str(repo_dir), "rev-parse", "--short", "HEAD"],
            text=True,
            stderr=subprocess.DEVNULL,
        ).strip()
    except Exception:
        pass

    return {
        "schema_version": 1,
        "built_at_commit": commit or None,
        "graphify_version": "blossom-ast-1.0",
        "nodes": nodes,
        "links": edges,
    }


def api_request(base_url: str, token: str, method: str, path: str, body=None):
    url = f"{base_url.rstrip('/')}/api/v1{path}"
    headers = {
        "Authorization": f"Bearer {token}",
        "Accept": "application/json",
    }
    data = None
    if body is not None:
        if isinstance(body, (bytes, bytearray)):
            data = body
        else:
            data = json.dumps(body).encode("utf-8")
        headers["Content-Type"] = "application/json"

    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=30) as resp:
        raw = resp.read().decode("utf-8")
        return json.loads(raw) if raw else None


def import_docs(repo_dir: Path, base_url: str, token: str, project_name: str):
    existing_paths: set[str] = set()
    try:
        notes = api_request(base_url, token, "GET", "/notes?limit=200") or []
        for n in notes:
            if isinstance(n, dict) and n.get("path"):
                existing_paths.add(n["path"])
    except Exception:
        pass

    md_files: list[Path] = []
    readme = repo_dir / "README.md"
    if readme.is_file():
        md_files.append(readme)
    docs_dir = repo_dir / "docs"
    if docs_dir.is_dir():
        md_files.extend(sorted(docs_dir.rglob("*.md")))

    imported_notes = 0
    for md in md_files[:20]:
        rel = md.relative_to(repo_dir).as_posix()
        content = md.read_text(encoding="utf-8", errors="ignore").strip()
        if not content:
            continue
        title = md.stem.replace("-", " ").replace("_", " ").title()
        for line in content.splitlines():
            s = line.strip()
            if s.startswith("#"):
                heading = s.lstrip("# ").strip()
                if heading:
                    title = heading[:120]
                    break
        sub_folder = Path(rel).parent.as_posix()
        folder_path = (
            f"Projects/{project_name}/"
            if sub_folder in ("", ".")
            else f"Projects/{project_name}/{sub_folder}/"
        )
        # Skip if note with same title already exists in folder
        expected_prefix = f"{folder_path}"
        if any(p.startswith(expected_prefix) and md.stem.lower() in p.lower() for p in existing_paths):
            continue
        try:
            api_request(
                base_url,
                token,
                "POST",
                "/notes",
                {
                    "title": title,
                    "path": folder_path,
                    "tags": [project_name.lower(), "docs", "codebase"],
                    "body_md": content[:32000],
                },
            )
            imported_notes += 1
        except urllib.error.HTTPError as e:
            if e.code not in (409, 422):
                raise

    facts = [
        {
            "kind": "summary",
            "scope": f"projects/{project_name.lower()}",
            "content": f"{project_name} is a Blender-style 3D scene editor and procedural Assembly Workbench for Litematica (Fabric) with over 400 Java/Kotlin source files.",
            "source_ref": "README.md",
            "confidence": 0.98,
        },
        {
            "kind": "reference",
            "scope": f"projects/{project_name.lower()}",
            "content": f"{project_name} architecture and Editor 2.0 design decisions are documented under docs/editor-2.0/ and docs/user-guide/.",
            "source_ref": "docs/README.md",
            "confidence": 0.95,
        },
    ]
    for f in facts:
        try:
            api_request(base_url, token, "POST", "/knowledge", f)
        except urllib.error.HTTPError as e:
            if e.code != 409:
                raise

    return imported_notes


def main():
    parser = argparse.ArgumentParser(description="Import local codebase into Blossom")
    parser.add_argument(
        "--repo",
        default="/Users/julianrabl/Documents/workflow_projects/Minecraft_mods/Vitruvius",
    )
    parser.add_argument("--name", default="Vitruvius")
    parser.add_argument("--project", default="Vitruvius")
    parser.add_argument("--repo-url", default="https://github.com/GermanCGArtist/Vitruvius")
    parser.add_argument("--url", default="http://127.0.0.1:8081")
    parser.add_argument("--token-file", default=".blossom-local/token")
    parser.add_argument("--import-docs", action="store_true")
    args = parser.parse_args()

    repo_dir = Path(args.repo).expanduser().resolve()
    if not repo_dir.is_dir():
        print(f"Repository directory not found: {repo_dir}", file=sys.stderr)
        sys.exit(1)

    token = os.environ.get("BLOSSOM_TOKEN")
    if not token:
        token_path = Path(args.token_file)
        if not token_path.is_file():
            print(f"Token file not found: {token_path}", file=sys.stderr)
            sys.exit(1)
        token = token_path.read_text(encoding="utf-8").strip()

    graph_payload = parse_repository(repo_dir)
    body = json.dumps(graph_payload).encode("utf-8")
    print(
        f"Parsed {repo_dir.name}: {len(graph_payload['nodes'])} nodes, "
        f"{len(graph_payload['links'])} edges ({len(body) / 1024:.1f} KiB)."
    )

    params = {
        "name": args.name,
        "project": args.project,
        "repo_url": args.repo_url,
    }
    if graph_payload.get("built_at_commit"):
        params["built_at_commit"] = graph_payload["built_at_commit"]
    query = urllib.parse.urlencode(params)
    res = api_request(args.url, token, "POST", f"/code-graphs?{query}", body=body)
    print(f"Uploaded code graph '{res['name']}' (id={res['id']}, nodes={res['node_count']}, edges={res['edge_count']}).")

    if args.import_docs:
        n_count = import_docs(repo_dir, args.url, token, args.project)
        print(f"Imported {n_count} documentation notes into Projects/{args.project}/.")


if __name__ == "__main__":
    main()
