# Documentation Map — docs/ Organization, Naming, and Lifecycle

Status: Semi-Active - Maintainers. Last reviewed: v2.4.1

Base: `rlyrvra/usagi@feature` = v2.4.1 (`8b13816`). Verified current state at
that commit; the migration below is written as commands so it is reviewable
and reversible.

Migration status: executed. The `docs/` move landed in `e9646cc` (0001-0005
created, the three GPU docs renumbered in), the examples counterpart
(`0004` section 3) landed in `11210b0` and the index/references commit that
follows it. What remains here is the scheme and the rules going forward.

## Contents

- [Current state and the problem](#current-state-and-the-problem)
- [The proposal](#the-proposal)
- [Naming convention](#naming-convention)
- [Target tree](#target-tree)
- [Migration plan](#migration-plan)
- [Doc lifecycle and headers](#doc-lifecycle-and-headers)
- [Writing rules (codified)](#writing-rules-codified)
- [Root-doc slimming policy](#root-doc-slimming-policy)
- [Where the new planning docs live](#where-the-new-planning-docs-live)

## Current state and the problem

Verified inventory at the base commit:

| Location | Files | Status |
| --- | --- | --- |
| Root (keep) | `README.md` (2321 lines), `README_DEV.md`, `DEVELOPING.md`, `ANDROID.md`, `CHANGELOG.md`, `CONTRIBUTING.md`, `THIRD_PARTY_LICENSES.md`, `UNLICENSE` | Correct at root |
| Root (misplaced) | `0102-wgpu-feasibility.md`, `0101-gpu-additions.md`, `0100-gpu-improvements.md` | Deep-dive planning docs with no home; they crowd the root and are invisible next to the entry-point docs |
| `docs/` | **does not exist** | — |
| `book/` | mdBook (upstream tutorials + 17 recipes) | Separate artifact, deployed to book.usagiengine.com; stays as is |
| `website/`, `templates/`, `about.md.hbs` | site + license tooling | Out of scope |

Problems this fixes:

1. **Root clutter vs. entry points.** The root should answer "start here" —
   user docs, dev docs, build guide, Android. Planning/verdict documents are
   neither and mix into the shelf.
2. **No place for future docs.** `0002-future-features.md`, `0003-implementation-plan.md`,
   workflow and repo-health docs have no natural home; without one they pile
   onto the root (the exact failure mode already visible).
3. **No index, no lifecycle.** A stray non-version heading already sits in
   `CHANGELOG.md` (line 212, `## Image binding (your followup 2, answered)`)
   — a symptom of "no schema anywhere". Docs get written, never retired.
4. **Rules exist but are not codified centrally.** The good rules (TOC,
   no-emoji, one-home-per-fact) live only in `0100-gpu-improvements.md`'s
   guardrails section. They belong in one place with a name.

## The proposal

One new directory, `docs/`, with **numbered prefixes** (as suggested — keep
`000N`), kebab-case slugs, and a `docs/README.md` index. Root stays
entry-points-only. `book/` stays upstream-shaped and separate.

- **Numbers are global and never reused**, so a URL/commit reference to
  `docs/0102-...` stays meaningful forever.
- **Number blocks group by kind**, so the prefix itself carries information:

| Block | Kind | Contents |
| --- | --- | --- |
| 0001–0099 | Process & planning | workflow standards, feature plans, repo health, doc map |
| 0100–0199 | Engine internals & GPU | the three GPU docs land here |
| 0200–0299 | Platform deep-dives | future per-platform notes beyond `ANDROID.md` |
| 0300–0399 | Feature design records | per-subsystem design write-ups as features land |
| 9000+ | Decisions (ADRs) | short "we chose X because Y" records, append-only |

- **Flat, not nested.** One directory, one index — subfolders inside `docs/`
  are the second problem to solve, not the first. The number blocks do the
  grouping. Revisit only if `docs/` passes ~30 files.

## Naming convention

```
docs/
  NNNN-kebab-case-slug.md       # lowercase, hyphens, no dates in the name
  README.md                     # the index (not numbered)
```

- The **slug states the topic, not the type**: `0100-gpu-improvements.md`,
  not `0100-gpu-improvements-plan-doc.md`.
- Renames are forbidden; supersede instead (see lifecycle) and keep the old
  number retired — inbound links break otherwise.
- Front-matter header (first three lines of every doc, plain markdown, no
  YAML tooling):

```markdown
# <Title>
Status: Active (Draft | Active | Superseded by NNNN-...) · Audience: Users | Devs | Maintainers · Last reviewed: v2.4.1
```

## Target tree

```
docs/
  README.md                      # index table (number, title, status, one-line "what/when to read")
  0001-workflow-standards.md     
  0002-future-features.md        
  0003-implementation-plan.md    
  0004-repository-health.md      
  0005-documentation-map.md      
  0100-gpu-improvements.md       # = 0100-gpu-improvements.md (moved)
  0101-gpu-additions.md          # = 0101-gpu-additions.md (moved)
  0102-wgpu-feasibility.md       # = 0102-wgpu-feasibility.md (moved)
  (9000+ decisions as they arise)
```

## Doc lifecycle and headers

- **Draft** — being written; not linked from the index yet.
- **Active** — linked from `docs/README.md`; maintained; updated on the same
  commit that changes the code it describes (same discipline as meta stubs).
- **Semi-Active** - maintained ONLY and only when trigger hits or maintainer has
pushed it for relevance again.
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

## Writing rules (codified)

These already governed the GPU docs; now they have one home:

1. **TOC required** for any doc longer than one screen (`## Contents` with
   anchors, as every doc in this set has).
2. **No emoji** in docs, code comments, or CHANGELOG.
3. **One home per fact.** README answers the user question once; a deep-dive
   doc holds the detail and README links it once; no section is copied
   between files (a summary + link is allowed; duplication is not).
4. **Tables over prose** for verdicts, matrices, and checklists; prose for
   reasoning. Every claim that was verified says what it was verified
   against (commit, file, line) — the house style of `0100-gpu-improvements.md`.
5. **Base header.** Every planning doc opens with the base commit it was
   written against (`Base: rlyrvra/usagi@feature = vX.Y.Z (sha)`), so a
   reader knows its shelf life.
6. **`deno fmt`** via `just fmt`; drift is tolerable, staleness is not —
   `Last reviewed:` in the header is updated whenever a doc is touched.
7. **CHANGELOG discipline** (fixes the line-212 symptom): version headings
   only (`## vX.Y.Z - Month D, YYYY`), freeform category labels are fine but
   must end in a colon (`Fixes:`, `Features:`), and no conversational
   headings. A stray heading gets folded into the nearest version's
   `Documentations:`/`Fixes:` entry at the next release prep.

## Root-doc slimming policy

The root stays four entry points + housekeeping. To keep `README.md`
(2321 lines) from growing without bound:

- User-facing API docs stay in README (the cheatsheet and per-module sections
  are the product — do not move them out; the engine's docs-in-README model
  is what `usagi init` copies into every project as `USAGI.md`).
- Engine internals belong to `README_DEV.md`; when a subsystem's internals
  section grows past ~80 lines, split it into `docs/03NN-<subsystem>.md` and
  leave a link + a 5-line summary at the original home.
- Planning/verdict docs never start at the root — they are born in `docs/`
  with a number. (This document is the exception that proves the rule: it
  was delivered at the root as a named deliverable, and its first migration
  commit moves it to `docs/0005-documentation-map.md`.)
- `ANDROID.md`, `DEVELOPING.md`, `CONTRIBUTING.md`, `CHANGELOG.md`,
  `THIRD_PARTY_LICENSES.md`, `UNLICENSE` stay put; they are entry points,
  tooling-owned, or legal files.
