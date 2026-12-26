#!/usr/bin/env python3
"""Generate crates/ferrumd-inline/data/html5_entities.json from Python's HTML5 entity table.

Only names terminated by ';' are kept (the `entities` package's decodeHTMLStrict semantics).
"""
import json
import html.entities

table = {k[:-1]: v for k, v in html.entities.html5.items() if k.endswith(";")}
with open("crates/ferrumd-inline/data/html5_entities.json", "w", encoding="utf-8") as f:
    json.dump({"entities": dict(sorted(table.items()))}, f, ensure_ascii=False, indent=0, sort_keys=True)
    f.write("\n")
print(len(table), "entities")
