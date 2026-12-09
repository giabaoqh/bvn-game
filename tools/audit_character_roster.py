"""Deterministic full roster & transformation graph auditor for BVN 3.5 assets."""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import sys
import xml.etree.ElementTree as ET
from collections import defaultdict

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import swf_abc
import swf_timeline

REPO_ROOT = TOOLS_DIR.parent
DEFAULT_IMPORTED = REPO_ROOT / "imported" / "assets"
DEFAULT_GENERATED = REPO_ROOT / "generated"


def _strip_xml_comments(path: pathlib.Path) -> ET.Element:
    text = path.read_text(encoding="utf-8", errors="replace")
    cleaned = re.sub(r"<!--.*?-->", "", text, flags=re.DOTALL)
    return ET.fromstring(cleaned)


def _find_action_sprites(doc: swf_timeline.SwfDocument) -> set[int]:
    act_cids: set[int] = set()
    for cid, sp in doc.sprites.items():
        lbls = set(sp.labels.values())
        if "站立" in lbls or "被打" in lbls or "砍1" in lbls:
            act_cids.add(cid)
    return act_cids


def _map_main_mc_frames(doc: swf_timeline.SwfDocument, act_cids: set[int]) -> tuple[int | None, dict[int, int]]:
    """Map 1-based main_mc frame -> action sprite character_id."""
    for cid, sp in doc.sprites.items():
        if len(sp.frames) <= 10 and any(e.character_id in act_cids for fr in sp.frames for e in fr.values()):
            mapping: dict[int, int] = {}
            for idx, fr in enumerate(sp.frames, 1):
                hits = [e.character_id for e in fr.values() if e.character_id in act_cids]
                if hits:
                    mapping[idx] = hits[0]
            if mapping:
                return cid, mapping
    # Some standalone/unused SWFs (e.g. minato.swf) place the action sprite on root frames.
    mapping = {}
    for idx, fr in enumerate(doc.root.frames, 1):
        hits = [e.character_id for e in fr.values() if e.character_id in act_cids]
        if hits:
            mapping[idx] = hits[0]
    if mapping:
        return 0, mapping
    return None, {}


def _load_fighter_xml(path: pathlib.Path) -> tuple[list[dict], list[str]]:
    root = _strip_xml_comments(path)
    entries: list[dict] = []
    seen: set[str] = set()
    duplicates: list[str] = []
    for node in root.findall("fighter"):
        fid = (node.get("id") or "").strip()
        if fid in seen:
            duplicates.append(fid)
        seen.add(fid)
        file_el = node.find("file")
        face_el = node.find("face")
        url = (file_el.get("url") or "").strip() if file_el is not None else ""
        sf_raw = (file_el.get("startFrame") or "").strip() if file_el is not None else ""
        start_frame = int(sf_raw) if sf_raw.isdigit() else 0
        bgm_el = node.find("bgm")
        entries.append(
            {
                "id": fid,
                "name": (node.get("name") or "").strip(),
                "comic_type": int(node.get("comic_type") or 0),
                "url": url,
                "start_frame": start_frame,
                "has_explicit_start_frame": sf_raw != "",
                "faces": {
                    "url": (face_el.get("url") or "").strip() if face_el is not None else "",
                    "big_url": (face_el.get("big_url") or "").strip() if face_el is not None else "",
                    "bar_url": (face_el.get("bar_url") or "").strip() if face_el is not None else "",
                    "win_url": (face_el.get("win_url") or "").strip() if face_el is not None else "",
                },
                "bgm_url": (bgm_el.get("url") or "").strip() if bgm_el is not None else "",
                "says_count": len(node.findall("./says/item")),
                "contact_friends": [x.text.strip() for x in node.findall("./contact/friend") if x.text and x.text.strip()],
                "contact_enemies": [x.text.strip() for x in node.findall("./contact/enemy") if x.text and x.text.strip()],
            }
        )
    return entries, duplicates


def _parse_select_xml(path: pathlib.Path) -> tuple[list[dict], list[dict]]:
    root = _strip_xml_comments(path)
    chars: list[dict] = []
    assists: list[dict] = []
    for section, dest in (("char_list", chars), ("assist_list", assists)):
        sec = root.find(section)
        if sec is None:
            continue
        for idx, item in enumerate(sec.findall(".//item")):
            item_id = (item.text or item.get("id") or "").strip()
            if not item_id:
                continue
            more = [x.strip() for x in (item.get("moreFighter") or "").split(",") if x.strip()]
            dest.append(
                {
                    "grid_index": idx,
                    "id": item_id,
                    "more_fighter": more,
                    "group": (item.get("group") or "").strip(),
                }
            )
    return chars, assists


def _parse_assist_xml(path: pathlib.Path) -> tuple[list[dict], list[str]]:
    root = _strip_xml_comments(path)
    entries: list[dict] = []
    seen: set[str] = set()
    dups: list[str] = []
    for node in root.findall("fighter"):
        aid = (node.get("id") or "").strip()
        if aid in seen:
            dups.append(aid)
        seen.add(aid)
        file_el = node.find("file")
        face_el = node.find("face")
        entries.append(
            {
                "id": aid,
                "name": (node.get("name") or "").strip(),
                "comic_type": int(node.get("comic_type") or 0),
                "url": (file_el.get("url") or "").strip() if file_el is not None else "",
                "faces": {
                    "url": (face_el.get("url") or "").strip() if face_el is not None else "",
                    "big_url": (face_el.get("big_url") or "").strip() if face_el is not None else "",
                    "bar_url": (face_el.get("bar_url") or "").strip() if face_el is not None else "",
                    "win_url": (face_el.get("win_url") or "").strip() if face_el is not None else "",
                },
            }
        )
    return entries, dups


def build_roster_audit(
    imported_root: pathlib.Path = DEFAULT_IMPORTED,
    generated_root: pathlib.Path = DEFAULT_GENERATED,
) -> tuple[dict, dict]:
    """Inspect all XML configs, SWFs, and faces -> (character_catalog, transformation_graph)."""
    cfg_dir = imported_root / "config"
    fighter_entries, dup_fighters = _load_fighter_xml(cfg_dir / "fighter.xml")
    assist_entries, dup_assists = _parse_assist_xml(cfg_dir / "assist.xml")
    select_chars, select_assists = _parse_select_xml(cfg_dir / "select.xml")
    salect_chars, _ = _parse_select_xml(cfg_dir / "salect.xml")
    mission_root = _strip_xml_comments(cfg_dir / "mission.xml")
    mosou_root = _strip_xml_comments(cfg_dir / "mosou.xml")

    mission_fighters = {
        node.get("fighter", "").strip()
        for node in mission_root.findall(".//enemy")
        if (node.get("fighter") or "").strip()
    }
    mission_fighters.update(
        node.get("id", "").strip()
        for node in mission_root.findall(".//mission")
        if (node.get("id") or "").strip()
    )
    mosou_fighters = {
        node.get("id", "").strip()
        for node in mosou_root.findall(".//*[@id]")
        if (node.get("id") or "").strip()
    }

    root_grid_ids: set[str] = set()
    more_parents_by_child: dict[str, list[str]] = defaultdict(list)
    more_children_by_parent: dict[str, list[str]] = {}
    for item in select_chars:
        pid = item["id"]
        root_grid_ids.add(pid)
        if item["more_fighter"]:
            more_children_by_parent[pid] = list(item["more_fighter"])
            for cid in item["more_fighter"]:
                more_parents_by_child[cid].append(pid)

    salect_ids = {x["id"] for x in salect_chars} | {c for x in salect_chars for c in x["more_fighter"]}

    native_chars_dir = generated_root / "characters"
    native_ids = {
        d.name
        for d in native_chars_dir.iterdir()
        if d.is_dir() and (d / "character.json").is_file()
    } if native_chars_dir.is_dir() else set()
    native_internal_stance_ids: set[str] = set()
    if native_chars_dir.is_dir():
        for d in native_chars_dir.iterdir():
            st_path = d / "internal_stances.json"
            if d.is_dir() and (d / "character.json").is_file() and st_path.is_file():
                try:
                    st_doc = json.loads(st_path.read_text(encoding="utf-8"))
                    for st in st_doc.get("stances", []):
                        if st.get("name"):
                            native_internal_stance_ids.add(f"{d.name}::{st['name']}")
                except (OSError, json.JSONDecodeError):
                    pass
    native_assists_dir = generated_root / "assists"
    native_assist_ids = {
        d.name
        for d in native_assists_dir.iterdir()
        if d.is_dir() and (d / "assist.json").is_file()
    } if native_assists_dir.is_dir() else set()

    # Cache parsed SWF documents and ABC metadata
    swf_docs: dict[str, swf_timeline.SwfDocument] = {}
    swf_abc_map: dict[str, dict[str, swf_abc.ClassAbcSummary]] = {}
    swf_holders: dict[str, tuple[int | None, dict[int, int]]] = {}
    missing_swfs: list[str] = []
    missing_faces: list[dict] = []

    def load_swf(rel_url: str) -> None:
        if not rel_url or rel_url in swf_docs:
            return
        full = imported_root / rel_url
        if not full.is_file():
            missing_swfs.append(rel_url)
            return
        doc = swf_timeline.SwfDocument.from_file(full)
        swf_docs[rel_url] = doc
        swf_abc_map[rel_url] = swf_abc.parse_swf_abc(full)
        act_cids = _find_action_sprites(doc)
        swf_holders[rel_url] = _map_main_mc_frames(doc, act_cids)

    by_id = {e["id"]: e for e in fighter_entries}
    by_swf_frame: dict[tuple[str, int], str] = {}
    for e in fighter_entries:
        if e["url"] and "xb/" not in e["url"] and e["has_explicit_start_frame"]:
            by_swf_frame[(e["url"], e["start_frame"])] = e["id"]

    # Track broken XML references
    all_select_referenced = root_grid_ids | set(more_parents_by_child.keys())
    broken_select_refs = sorted(fid for fid in all_select_referenced if fid not in by_id)

    fighters_out: list[dict] = []
    npcs_out: list[dict] = []
    edges: list[dict] = []
    in_degree: dict[str, int] = defaultdict(int)
    out_edges_by_src: dict[str, list[dict]] = defaultdict(list)

    for e in fighter_entries:
        fid = e["id"]
        url = e["url"]
        is_random = fid.startswith("random")
        is_npc = url.startswith("fighter/xb/")
        if url:
            load_swf(url)

        face_status: dict[str, bool] = {}
        for fk, fv in e["faces"].items():
            if fv:
                exists = (imported_root / fv).is_file()
                face_status[fk] = exists
                if not exists:
                    missing_faces.append({"id": fid, "field": fk, "path": fv})

        if is_random:
            category = "meta_random"
        elif is_npc:
            category = "mosou_enemy_npc"
        else:
            in_root = fid in root_grid_ids
            in_sub = fid in more_parents_by_child
            is_old = fid.endswith("_old")
            if is_old:
                category = "legacy_old_variant"
            elif in_root and in_sub:
                category = "dual_listed_variant"
            elif in_root:
                category = "root_grid_fighter"
            elif in_sub:
                category = "sub_menu_transformation"
            else:
                category = "unlisted_fighter_xml"

        doc = swf_docs.get(url)
        holder_cid, frame_map = swf_holders.get(url, (None, {}))
        main_mc_frame = (e["start_frame"] + 1) if e["has_explicit_start_frame"] else None
        action_cid = frame_map.get(main_mc_frame) if main_mc_frame is not None else None
        action_symbol = doc.symbols.get(action_cid, "") if (doc and action_cid is not None) else ""
        action_sp = doc.sprites.get(action_cid) if (doc and action_cid is not None) else None

        # Detect outgoing transformation edges from this form's ABC class + frame labels
        form_edges: list[dict] = []
        if action_symbol and url in swf_abc_map and not is_npc and not is_random:
            cls_short = action_symbol.split(".")[-1]
            abc_cls = swf_abc_map[url].get(cls_short)
            if abc_cls and "doWanKai" in abc_cls.called_methods:
                raw_calls = abc_cls.call_args_by_method.get("doWanKai", [])
                wk_labels = sorted(lbl for lbl in (action_sp.labels.values() if action_sp else []) if lbl.startswith("万解"))
                for call_idx, args in enumerate(raw_calls):
                    param = args[0] if args and isinstance(args[0], int) else 0
                    target_main_frame = (main_mc_frame + 1) if (param == 0 and main_mc_frame is not None) else (param if isinstance(param, int) and param > 0 else None)
                    # Note: if obfuscated stack returned None, fall back sequentially if unambiguous
                    if target_main_frame is None and main_mc_frame is not None and (main_mc_frame + 1) in frame_map:
                        target_main_frame = main_mc_frame + 1
                    target_start_frame = (target_main_frame - 1) if target_main_frame is not None else None
                    target_id = by_swf_frame.get((url, target_start_frame)) if target_start_frame is not None else None
                    edge = {
                        "source_id": fid,
                        "target_id": target_id,
                        "source_swf": url,
                        "mechanism": "doWanKai",
                        "param": param,
                        "target_main_mc_frame": target_main_frame,
                        "target_start_frame": target_start_frame,
                        "trigger_labels": wk_labels,
                        "reversible": False,
                        "listed_in_fighter_xml": target_id is not None,
                        "native_supported": (fid in native_ids and target_id in native_ids),
                    }
                    if not any(x["target_id"] == edge["target_id"] and x["param"] == edge["param"] for x in form_edges):
                        form_edges.append(edge)
                        edges.append(edge)
                        out_edges_by_src[fid].append(edge)
                        if target_id:
                            in_degree[target_id] += 1

        record = {
            "id": fid,
            "name": e["name"],
            "comic_type": e["comic_type"],
            "url": url,
            "start_frame": e["start_frame"] if e["has_explicit_start_frame"] else None,
            "main_mc_holder_sprite_id": holder_cid,
            "main_mc_frame": main_mc_frame,
            "action_sprite_id": action_cid,
            "action_sprite_symbol": action_symbol or None,
            "swf_frame_count": action_sp.frame_count if action_sp else 0,
            "swf_label_count": len(set(action_sp.labels.values())) if action_sp else 0,
            "category": category,
            "select_root_grid": fid in root_grid_ids,
            "select_parent_ids": sorted(more_parents_by_child.get(fid, [])),
            "select_more_children": more_children_by_parent.get(fid, []),
            "in_salect_xml": fid in salect_ids,
            "in_mission_xml": fid in mission_fighters,
            "in_mosou_xml": fid in mosou_fighters,
            "faces": e["faces"],
            "faces_present": face_status,
            "bgm_url": e["bgm_url"] or None,
            "native_status": "implemented" if fid in native_ids else "not_ported",
            "transformation_targets": [x["target_id"] for x in form_edges if x["target_id"]],
        }
        if is_npc:
            npcs_out.append(record)
        elif not is_random:
            fighters_out.append(record)

    # Check sasuke_susanoo unlisted internal stance swap (main_mc frame 2 <-> frame 3 `须作能乎_40`)
    if "fighter/sasuke_susanoo.swf" in swf_docs:
        sdoc = swf_docs["fighter/sasuke_susanoo.swf"]
        _, fmap = swf_holders.get("fighter/sasuke_susanoo.swf", (None, {}))
        if 3 in fmap:
            s3_cid = fmap[3]
            s3_sp = sdoc.sprites[s3_cid]
            internal_id = "sasuke_susanoo::form_susanoo"
            stance_native = "sasuke_susanoo" in native_ids and internal_id in native_internal_stance_ids
            edges.append(
                {
                    "source_id": "sasuke_susanoo",
                    "target_id": internal_id,
                    "source_swf": "fighter/sasuke_susanoo.swf",
                    "mechanism": "main_mc_gotoAndStop(3)",
                    "param": 3,
                    "target_main_mc_frame": 3,
                    "target_start_frame": 2,
                    "trigger_labels": ["超必杀", "瞬步"],
                    "reversible": True,
                    "listed_in_fighter_xml": False,
                    "native_supported": stance_native,
                }
            )
            edges.append(
                {
                    "source_id": internal_id,
                    "target_id": "sasuke_susanoo",
                    "source_swf": "fighter/sasuke_susanoo.swf",
                    "mechanism": "main_mc_gotoAndStop(2)",
                    "param": 2,
                    "target_main_mc_frame": 2,
                    "target_start_frame": 1,
                    "trigger_labels": ["站立", "超时/恢复"],
                    "reversible": True,
                    "listed_in_fighter_xml": True,
                    "native_supported": stance_native,
                }
            )
            in_degree[internal_id] += 1
            in_degree["sasuke_susanoo"] += 1

    # Detect unlinked fighter SWFs on disk (e.g. fighter/minato.swf)
    referenced_fighter_urls = {e["url"] for e in fighter_entries if e["url"]}
    unlinked_fighter_swfs: list[dict] = []
    for swf_path in sorted((imported_root / "fighter").glob("*.swf")):
        rel = f"fighter/{swf_path.name}"
        if rel not in referenced_fighter_urls:
            load_swf(rel)
            doc = swf_docs[rel]
            holder_cid, fmap = swf_holders.get(rel, (None, {}))
            first_cid = next(iter(fmap.values()), None)
            sp = doc.sprites.get(first_cid) if first_cid is not None else None
            unlinked_fighter_swfs.append(
                {
                    "id": swf_path.stem,
                    "url": rel,
                    "size_bytes": swf_path.stat().st_size,
                    "action_sprite_id": first_cid,
                    "action_sprite_symbol": doc.symbols.get(first_cid, "") if first_cid is not None else None,
                    "swf_frame_count": sp.frame_count if sp else 0,
                    "swf_label_count": len(set(sp.labels.values())) if sp else 0,
                }
            )

    # Assists inventory & unused assist SWFs / face PNGs
    referenced_assist_urls = {a["url"] for a in assist_entries if a["url"]}
    for a in assist_entries:
        if a["url"] and not (imported_root / a["url"]).is_file():
            missing_swfs.append(a["url"])
        for fk, fv in a["faces"].items():
            if fv and not (imported_root / fv).is_file():
                missing_faces.append({"id": f"assist:{a['id']}", "field": fk, "path": fv})

    unlinked_assist_swfs = sorted(
        f"fighter/fz/{p.name}"
        for p in (imported_root / "fighter" / "fz").glob("*.swf")
        if f"fighter/fz/{p.name}" not in referenced_assist_urls
    )
    referenced_faces = {
        fv
        for e in [*fighter_entries, *assist_entries]
        for fv in e["faces"].values()
        if fv
    } | {
        "face/random.png",
        "face/random_bleach.png",
        "face/random_naruto.png",
        "face/random_big.png",
        "face/random_bar.png",
    }
    unused_face_pngs = sorted(
        f"face/{p.name}"
        for p in (imported_root / "face").glob("*.png")
        if f"face/{p.name}" not in referenced_faces
    )

    # Cycle detection specifically on doWanKai transformation DAG
    wankai_adj: dict[str, list[str]] = defaultdict(list)
    for ed in edges:
        if ed["mechanism"] == "doWanKai" and ed["target_id"]:
            wankai_adj[ed["source_id"]].append(ed["target_id"])
    visiting: set[str] = set()
    visited: set[str] = set()
    wankai_cycles: list[str] = []

    def dfs_dag(u: str) -> None:
        if u in visited:
            return
        if u in visiting:
            wankai_cycles.append(u)
            return
        visiting.add(u)
        for v in wankai_adj.get(u, []):
            dfs_dag(v)
        visiting.remove(u)
        visited.add(u)

    for node_id in sorted(by_id):
        dfs_dag(node_id)

    # Patch transformation_sources onto fighters_out
    sources_by_target: dict[str, list[str]] = defaultdict(list)
    for ed in edges:
        if ed["target_id"] and ed["source_id"]:
            sources_by_target[ed["target_id"]].append(ed["source_id"])
    for f in fighters_out:
        f["transformation_sources"] = sorted(set(sources_by_target.get(f["id"], [])))

    catalog = {
        "schema_version": 1,
        "summary": {
            "total_fighter_xml_entries": len(fighter_entries),
            "playable_fighter_entries": len(fighters_out),
            "playable_root_grid": sum(1 for x in fighters_out if x["category"] == "root_grid_fighter"),
            "playable_dual_listed": sum(1 for x in fighters_out if x["category"] == "dual_listed_variant"),
            "playable_sub_menu_transformations": sum(1 for x in fighters_out if x["category"] == "sub_menu_transformation"),
            "playable_legacy_old_variants": sum(1 for x in fighters_out if x["category"] == "legacy_old_variant"),
            "select_xml_char_grid_items": len(select_chars),
            "select_xml_playable_items": sum(1 for x in select_chars if not x["id"].startswith("random")),
            "meta_random_entries": sum(1 for e in fighter_entries if e["id"].startswith("random")),
            "mosou_enemy_npc_entries": len(npcs_out),
            "unused_fighter_swfs_count": len(unlinked_fighter_swfs),
            "assist_xml_entries": len(assist_entries),
            "playable_assist_entries": sum(1 for a in assist_entries if not a["id"].startswith("random")),
            "unused_assist_swfs_count": len(unlinked_assist_swfs),
            "unused_face_pngs_count": len(unused_face_pngs),
            "native_implemented_variants": len(native_ids),
            "native_implemented_assists": len(native_assist_ids),
            "wankai_transformation_edges": sum(1 for e in edges if e["mechanism"] == "doWanKai"),
            "internal_stance_swap_edges": sum(1 for e in edges if e["mechanism"] != "doWanKai"),
        },
        "validation_checks": {
            "duplicate_fighter_ids": sorted(dup_fighters),
            "duplicate_assist_ids": sorted(dup_assists),
            "missing_swfs": sorted(missing_swfs),
            "missing_faces": missing_faces,
            "broken_select_xml_refs": broken_select_refs,
            "wankai_dag_cycles": sorted(set(wankai_cycles)),
            "passed": not (dup_fighters or dup_assists or missing_swfs or missing_faces or broken_select_refs or wankai_cycles),
        },
        "playable_fighters": sorted(fighters_out, key=lambda x: x["id"]),
        "mosou_enemy_npcs": sorted(npcs_out, key=lambda x: x["id"]),
        "unlinked_fighter_swfs": unlinked_fighter_swfs,
        "assists": [
            {
                "id": a["id"],
                "name": a["name"],
                "comic_type": a["comic_type"],
                "url": a["url"] or None,
                "native_status": "implemented" if a["id"] in native_assist_ids else "not_ported",
            }
            for a in assist_entries
            if not a["id"].startswith("random")
        ],
        "unlinked_assist_swfs": unlinked_assist_swfs,
        "unused_face_pngs": unused_face_pngs,
    }

    graph = {
        "schema_version": 1,
        "summary": {
            "total_edges": len(edges),
            "wankai_dag_edges": sum(1 for e in edges if e["mechanism"] == "doWanKai"),
            "internal_reversible_edges": sum(1 for e in edges if e["mechanism"] != "doWanKai"),
            "wankai_dag_is_acyclic": len(wankai_cycles) == 0,
            "native_supported_edges": sum(1 for e in edges if e["native_supported"]),
            "missing_target_bundles_for_native_chars": sorted(
                {
                    e["target_id"]
                    for e in edges
                    if e["source_id"] in native_ids
                    and e["target_id"]
                    and e["target_id"] not in native_ids
                    and e["target_id"] not in native_internal_stance_ids
                }
            ),
        },
        "edges": sorted(edges, key=lambda e: (e["source_id"], str(e["target_id"] or ""), e["mechanism"])),
    }
    return catalog, graph


def main() -> None:
    parser = argparse.ArgumentParser(description="Audit full BVN 3.5 character roster and transformation graph.")
    parser.add_argument("--imported", type=pathlib.Path, default=DEFAULT_IMPORTED)
    parser.add_argument("--generated", type=pathlib.Path, default=DEFAULT_GENERATED)
    parser.add_argument("--out-dir", type=pathlib.Path, default=DEFAULT_GENERATED / "catalog")
    parser.add_argument("--strict", action="store_true", help="Exit non-zero if validation_checks fails.")
    args = parser.parse_args()

    catalog, graph = build_roster_audit(args.imported, args.generated)
    args.out_dir.mkdir(parents=True, exist_ok=True)
    cat_path = args.out_dir / "character_catalog.json"
    graph_path = args.out_dir / "transformation_graph.json"
    cat_path.write_text(json.dumps(catalog, indent=2, ensure_ascii=False, sort_keys=True) + "\n", encoding="utf-8")
    graph_path.write_text(json.dumps(graph, indent=2, ensure_ascii=False, sort_keys=True) + "\n", encoding="utf-8")

    s = catalog["summary"]
    print(
        f"Roster audit OK: {s['playable_fighter_entries']} playable fighters "
        f"({s['playable_root_grid']} root + {s['playable_dual_listed']} dual + "
        f"{s['playable_sub_menu_transformations']} sub + {s['playable_legacy_old_variants']} old), "
        f"{s['mosou_enemy_npc_entries']} NPCs, {s['playable_assist_entries']} assists, "
        f"{s['wankai_transformation_edges']} doWanKai edges, {s['internal_stance_swap_edges']} internal swap edges."
    )
    if args.strict and not catalog["validation_checks"]["passed"]:
        raise SystemExit(f"Roster validation failed: {catalog['validation_checks']}")


if __name__ == "__main__":
    main()
