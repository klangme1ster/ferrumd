# Ideas

- [ ] 2026-12-26: Math formulas - shown as source for now; wait and see how many users ask, the program has to stay slim and fast
- [ ] 2026-12-26: Diagrams (Mermaid and others) - as above; no browser engine for them
- [ ] 2026-12-26: Add-on modules for math and diagrams - separate helper programs in a fixed folder, installed only by those who need them and started only when such a block comes into view; source in, SVG out, ended when no longer needed. Without them the block stays source. A document never decides what is started, and FerruMD downloads nothing. Open: baseline of inline formulas, a Mermaid renderer without a browser engine. Math first. Rejected: dynamic libraries (no stable Rust ABI, a crash takes the editor along), WebAssembly (its runtime would be in the core for everyone)
