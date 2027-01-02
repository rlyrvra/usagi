# README.md — Index Table

- **Draft** — being written; rough draft proposals.
- **Active** — actively maintained and must-read; updated on the same
  commit that changes the code it describes (same discipline as meta stubs).
- **Semi-Active** - docs is maintained as when referenced only. Doc either has
nearly executed, waiting for certain triggers, or is still being planned. 
Read only when maintainer has pushed for it. 
- **Finished** - kept as record only; not actively maintained but can be viewed
should it be relevant or referenced by other files.
- **Superseded** — keep the file, flip the header
  (`Status: Superseded by NNNN-...`), add a one-line pointer at the top;
  never delete. History is part of the record (the GPU docs' verdict tables
  are exactly the kind of artifact that stays useful after supersession).
- **Decision records (9000+)** — append-only, one page each: context, the
  choice, why, what would change our mind. First candidates when adopted:
  "GL 4.3 desktop default" (the sola fork change), "module-identity live
  reload semantics", "immediate-mode renderer (no draw list)".
- The index is the only place that lists everything; each doc links *down*
  into at most one deeper doc, never sideways into a sibling's whole content
  (one-home-per-fact).

| # | Doc | Status | Read it when |
| --- | --- | --- | --- |
| 0001 | Workflow Standards | Active | Starting any feature or engine change |
| 0002 | Future Features | Semi-Active | Design Plan for Upcoming Subsystems — Phases 1-3 landed v3.0.0 |
| 0003 | Implementation Plan | Semi-Active | Engine Implementation Plans for `0002-future-features.md` — P1.1-P3.3 landed v3.0.0 |
| 0004 | Repository Health | Active | Repository Health, Maintenance, and Scaling |
| 0005 | Documentation Map | Semi-Active | docs/ Organization, Naming, and Lifecycle |
| 0010 | Glossary | Active | The fork's locked terminology; add new terms here on the commit that introduces them |
| 0100 | GPU Improvements | Semi-Active | Touching gpu.rs, compute, or platform GPU work |
| 0101 | GPU Additions | Finished | What To Add To Push The GPU (Verdicts) |
| 0102 | WebGPU For Usagi | Finished | Feasibility, Evaluation, Phased Plan |
| 0103 | Video Playback | Draft | Cutscenes, openings, and tutorial videos: libvlc vs the alternatives |
| 0104 | Testing Checklists | Active | Guarding every local dev-series commit (the 3.0.0 cycle): per-series gates, manual steps, sign-off log |
| 0105 | ImpactJS Shim | Draft | The Impact game model on the usagi surface: shim plan + attempt (examples/impactjs) |
| 0106 | ImpactJS Parity | Draft | Porting ImpactJS's feature set: the boundary rule, feature map, staged plan |
| 0107 | Future Features — Evolved (ECS) | Active | SUPERSEDES 0002: the engine ships evolved.lua (the `evolved` global), the OOP-to-ECS translation, the staged E0-E4 plan |
| 0108 | The Native Editor | Active | Weltmeister folded into Usagi: the feature map, the library research, the attempt (examples/impactjs/editor), the E2 roadmap |
| 0110 | GPU Particle Expansion | Active | The v2 pool record (28 f32), the sprite-particle + 4-stop gradient designs (unbuilt), and the Android GLES 3.1 / web compute plan riding 0100 P1 |
| 0111 | Camera View | Active | The flicker root cause (drop flushes the batch camera-live), the zoom model, and the camera.view() culling pattern |
| 0112 | usagi_shapes | Shapes & Effects Plan | Active | The fork's shape philosophy (the star already has a name), the landed wave 1 (fills + Draw/Fire/Follow effects), the standing waves 2-4 plan |
| 0113 | Shim Maintenance | Active | THE entry point for everything shim-related: the shim registry, the maintenance triggers, SHIM-SEMVER, the decoupling from the main workflow |
| 0114 | Shim Package Architecture | Active | The shimming feature (implemented at v3.2.0): non-invasive packing, the orchestrator split, lib/compat.lua, the scanner, the manifest contract, the migration record |
| 0115 | Love2D Shim | Active | The graduation-pathway shim: the full supported-API registry with semantic versions, the mapping, the gaps, the verification recipe |
| 0116 | Pico-8 Shim | Semi-Active | The inbound muscle-memory shim: covered/missing tables, preserved behaviors, packing notes |
| 0117 | Writing JIT-friendly Lua | Active | Decoding a jit_report (the error-number table), the wrap.lua:7 blacklist cascade case study, the abort taxonomy, and the measurement workflow |
| 0118 | JIT Aborts Field Guide | Active | The second field report decoded (post-wrap-fix): side-trace register inheritance, sweep traces, the pcall boundary, the fixed-arity idiom, closure hoisting, the healthy-report signature |
| 0119 | The Web-JS Target: Usagi Syntax on ThreeJS | Active | The graduation plan: ThreeJS over Phaser/PixiJS, the wasmoon VM choice, the boot parity contract, the measured flagship API surface, the renderer mapping, capability tiers, milestones |
| 0120 | Android Screen Fit | Active | The 16:10 field regression decoded (the frozen-screen root-cause chain), the sola v1.7 window-sync fix, the fit contract table, the golden regression matrix, the device verification recipe |
| 0121 | Named-Image Performance | Active | The baked-particles frame-drop decoded (texture binds + flush churn), the 2048x2048 atlas (shelf packer, pad, g3d lazy textures, palette re-bake via page recompose), the gfx_batch v1.3 ordered merge queue, the binds counter, the sprite_atlas kill switch |
| 0122 | Batch-Queue Corruption | Active | The "a line covers the screen" field report decoded (stale cross-kind pooled run entries, the raw_len whole-list read, the mid-drain queue tear), the gfx_batch v1.3.1 exact-list + total-drain fix, the diagnosable batch-entry errors (fe/fe_entry/fe_err), the atlas-not-implicated proof |
| 9000 | Decision: Desktop GL 4.3 Default | Accepted | Why desktop Windows/Linux request a 4.3 core context |
| 9001 | Decision: Module Identity on Live Reload | Accepted | Why reload rewires + merges onto the old module table |
| 9002 | Decision: Immediate-Mode Renderer | Accepted | Why there is no retained draw list |


