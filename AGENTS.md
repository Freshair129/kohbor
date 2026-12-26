# Agent instructions for Kohbor / เกาะเบาะ

## Mission

Build Kohbor / เกาะเบาะ, the desktop companion described in this package. The product owner has selected the name; do not reopen naming as a delegated task. Design an original presentation identity and use functional module names internally. Preserve the target behavior and consent boundaries.

## Read order and authority

Read README, docs/product/PRD.md, docs/requirements/SRS.md, docs/governance/DOCUMENT-CONTROL.md and docs/governance/DECISION-LOG.md, then the relevant design, use cases and verification procedures. Read applicable views in docs/diagrams/README.md with their guard notes; edit Mermaid sources and regenerate images together when a governing requirement changes. PRD/SRS define one baseline; contracts/requirements.json is its structured representation. A mismatch is a defect to repair, not a competing authority. For SRS.md and DECISION-LOG.md, read the sections and ids the task cites, not the whole file.

Then route by domain: read docs/INDEX.md (the only index of documents), docs/domains/README.md (the domain registry) and the card of every domain you will touch (docs/domains/<id>/CARD.md). A card is a map, not evidence: it holds only facts that have no other home plus ids that point to the home, and the authority order above is unchanged. A card marked stale or contradicted by a decision, a requirement, code or a test is wrong; report the gap instead of trusting it.

- Separate inherited targets, proposed schemas, implementation choices and unverified assumptions.
- A conflict is a decision to resolve, not permission to choose whichever behavior is easiest.
- Open decisions block only their named dependencies. Continue independent authorized work.
- User data never leaves the player's machine without the player's informed, revocable consent: off by default, a separate opt-in per purpose that names the exact fields and the recipient (docs/security/SECURITY-PRIVACY.md consent states). Screen images, crops and live game state are user data under this rule; the owner lifted the blanket ban on sending them to a server on 2026-12-09, so they may be sent only through such a consented flow. Downloads of public, non-user data (for example per-build game data) need no consent but must send nothing beyond an ordinary HTTPS request.
- Do not add cloud data, paid services, unconsented telemetry, game automation, extra platforms or product features because a dependency makes them convenient. A consented data flow still needs its own owner-approved change request and consent specification before implementation.
- Unknown is a real state. Never fill production with fixture data, fabricated readiness, unobserved enemy fields, or default values masquerading as measurements.

## Data specification (events and game-state data)

The specification of events and of Dota 2 game-state (GSI) data has one home: `contracts/event-catalog.json` for events and `docs/data/*.json` for GSI blocks, fields, detection rules and capture findings (see docs/data/README.md). The owner reads it as the offline page `docs/data/spec-view.html`, generated from those files by `tools/spec_view_build.py`. The cloud Artifact "Kohbor Data Spec" is no longer maintained and is not a source.

- Before you write or change anything that describes an event, a GSI block or field, a detection rule or a capture result, read those files. Do not write a second description in a document, a card or a code comment; link to the files instead.
- When you change one of those files, in the same task run `python -I -B tools/spec_view_build.py` to regenerate the offline page, make the code and tests match, and run `python tools/update_manifest.py --check`.
- When code starts or stops reading a GSI path, follow the code-to-file rule in docs/data/README.md (rule 3) in the same commit. A mismatch between the files, the offline page, the documents and the code is a defect to repair, not a competing authority.
- The checks that exist today are listed in docs/data/README.md. Do not claim more consistency than they enforce.

## Identity

The owner-selected display names are Kohbor and เกาะเบาะ, recorded in contracts/product-identity.json. This records the name decision only: DEC-NAME remains delegated for the unfrozen technical identity. Before creating the application skeleton, complete that existing manifest and freeze app/package IDs, data directory, URI scheme and signature/hash namespaces in coordination with their interface and trust contracts. Determine an update origin only when the corresponding service is specified; do not infer a domain or endpoint from the product name. contracts/product-identity.example.json illustrates the remaining fields and is not a completed identity.

Original logo, character, palette, typography and other visual design remain delegated under DEC-VISUALS. Any later owner-approved display-name change is independent of stable technical IDs. Do not bring source-brand assets, secrets, real-person voices or legacy trust roots into the new product. Compatibility with an older product is not promised.

## Work policy

Use a normal feature branch in its own worktree for every task that writes. One active writer owns each mutable file area. Read-only reviewers may share it. One branch with an active writer has one worktree; record owner, task and disposal conditions. Tasks of the same feature reuse that worktree one writer at a time. At most two feature worktrees have a writer at once, plus one for the build desk. Never create a worktree for reading or review.

Workspace shape. The primary checkout stays on `main` and is not used for feature work; each pull request has one feature branch. A worktree is created only under the rule above and is recorded in the claim of its branch with owner, task and disposal condition. A test branch (`test/YYYYMMDD-n`) belongs to the build desk, is cut from `origin/main` for each round, has no pull request, is never pushed or merged, and is never the base of other work. A cargo lane belongs to exactly one live worktree. When a pull request is merged or closed, its branch, worktree and cargo lane are listed for deletion in the next janitor report. The report only lists: each deletion still needs the owner's written decision for that item. An app side session works under its own claim, opened by its parent with `claim.py open --parent`, and never wider than the parent's write area.

Keep shared contracts and generated files under one integration owner. Before editing, check working-tree status, existing branches and active task ownership. Preserve others' work. Do not reset, force-push, delete a checkout, or rewrite shared history as a routine recovery.

Coordination state lives outside the repository in the coordination ledger `F:\kohbor-coord\` (see its README): one claim file per task, and a registry of branches, worktrees and private copies. Before the first write, list the claims and open yours for your write areas; at the end of the task close it and register what you created. A claim expires only on paper: an expired claim does not free its area, so check that the holder is gone and ask the owner. Deleting a branch, worktree or folder needs the owner's written decision for that item; the janitor report only proposes. Only the owner can delegate approval of code and document work to an agent, and only under a versioned charter that the owner has confirmed (docs/domains/<id>/CHARTER.json with enabled true); if the ledger cannot be read or `DELEGATION-OFF` exists, delegation is off. Even then these stay with the owner: taste, rights and legal questions, merge to main, push or pull request, release, deployment, signing, publishing, payments and paid services, deleting user data or unregistered work, any change to requirements, scope or thresholds, anything outward-facing or irreversible, and any change to a charter or to this file. A delegated approval never grants commit, push, pull request or merge authority. Never record an agent review or an agent-delegated approval as human or owner approval. (The ledger location can be overridden with `KOHBOR_COORD_DIR`.)

Before creating a branch or worktree, committing, pushing or opening a pull request, read docs/governance/GIT-POLICY.md. Authority stays in this file. Read the needed sections of: docs/governance/AGENT-ROUTING.md before starting a task (stop gates, model, risk); docs/delivery/AGENT-WORKFLOW.md before delegating, queuing or taking over work; docs/governance/AGENT-CONTROLS.md before fixing a defect or writing a decision.

Write the cause before the fix. A defect in merged or released code gets no code fix until its confirmed cause and the evidence are written down; docs/governance/DOC-STRUCTURE.md says when a full RCA is required. Reproduction, diagnostics and failing tests may come first. An urgent mitigation needs the owner's approval, is labelled as a mitigation and does not close the defect.

Decide before you build. A choice that meets the decision triggers in docs/governance/DOC-STRUCTURE.md is recorded and accepted by the person who owns it before code depends on it. An agent drafts the record; it never marks its own draft as an owner decision.

## Tester handoff before the test build

Work that can be seen or heard in the app is tested before it is merged. The build desk makes one combined test build from the current test branch for many sessions, at most two rounds a day, so the tester needs to know what each session changed and what counts as a pass. A result is valid only for the tested commit and artifact hash; it is not evidence for a release build.

- Before your work enters the build queue, copy `F:\kohbor-coord\handoffs\TESTER-TEMPLATE.md` to `handoffs\YYYY-MM-DD-tester-handoff-<topic>.md` in the same ledger, fill it in Thai and give it to the build desk. After the test, record the result in the same file; do not write a second one. It holds what was done, the steps, the acceptance criteria (AC) of each step, the success criteria (SC) of the whole set and an empty result table.
- Take button names, spoken lines and trigger conditions from the code at the queued commit, not from the pull request text. Mark a step that cannot be tried as BLOCKED, never as passed.
- One handoff covers one session. A side session reports to its parent, and the parent's handoff covers both.
- If nothing in the work can be seen or heard in the app (documents, test tooling), write no handoff; say so in the closing report.
- This rule grants no push authority and no authority to merge into `main`. The build desk may create local merge commits on the test branch only. `handoffs\TEMPLATE.md` is a different form: it hands work to another session.

## Documentation delegation to the PM

The product owner delegates documentation writing to the PM agent (Dek Kohbor) and to the documentation agents the PM names in its task register. This section changes who may write the files below; it does not change anything else in this file.

- **Writable by the PM and its documentation agents:** `docs/domains/*/CARD.md`, `docs/domains/*/state.json`, and the rows of `docs/INDEX.md` (links, status text, counts). Also new notes under `docs/governance/records/` that copy owner words with a provenance line (coord path and sha256), without editing them.
- **Never writable by them (owner or integration owner only):** this file, `PROMPT.md`, `contracts/**`, `docs/requirements/SRS.md` and `RTM.csv` (generated), `package-manifest.json` (generated; regenerate with `tools/update_manifest.py`), every decision text in `docs/governance/DECISION-LOG.md` and `contracts/decisions.json`, charters, and all code, tests and fixtures. They propose changes to these as text or as a patch file; they do not apply them.
- **Conditions.** Open a claim in the coordination ledger before the first write and close it at the end. Work on a feature branch in an owned checkout. Each changed line of a card ends with a decision id, requirement id or path, as the card format requires. Never write a requirement status, a PASS, an approval, or an owner statement that has no source in a file; cite the file. A card stays a map, not evidence: the authority order above does not change.
- **Before writing new documentation or starting a feature description,** ask the Doc Router agent whether the topic already has a home (INDEX, requirements, decisions, DECISION-LOG, `docs/data`, coord reports, code) and link to that home instead of writing a second one. State the search terms and the number of hits in the task record.
- **What stays with the owner.** Commit authority beyond the feature branch, push, pull request, merge to `main`, release, deleting anything, and the approval of this delegation. An agent review or a PM approval is never recorded as owner approval. If the ledger cannot be read or `DELEGATION-OFF` exists, this delegation is off.

## Implementation and evidence

Implement dependency-ordered vertical slices from docs/delivery/SDP.md. Pin actual dependencies and toolchains after the feasibility spike; do not label an untested model or patch dataset compatible.

For each slice, update docs/requirements/RTM.csv through its registry: product need IDs, requirement IDs, design components, real implementation/test references and evidence receipts. Report changed modules, actual commands/results, observed limits, decisions made, open dependencies and next concrete work. Source checks, synthetic tests, Windows native tests, live matches, acoustic timing and resource/FPS measurements are distinct evidence classes.

Do not mark SKIP, unavailable hardware, a screenshot or a synthetic fixture as PASS for another evidence class. Bind every acceptance result to exact source revision and artifact hash. Do not weaken a threshold after seeing a failure.

No publish, production deployment, payment activation, release signing or destruction of user data follows merely from a request to build the new application. Prepare concrete reviewable artifacts and use the authorization available in the active task.
