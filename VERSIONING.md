# Versioning (draft)

Phase 2 (Specification) — [`ROADMAP.md`](./ROADMAP.md) item 8b: what `capsule.yaml`'s `spec_version` field (see [`FORMAT.md`](./FORMAT.md)) actually promises, and what changes it on. Prompted by a Phase 5 outreach conversation (Sally DeBauche, Stanford, 2026-12-16) about what it would actually take for an institution to adopt this as a format they'd accept donations under — a question that assumes the format itself is a stable, identifiable thing, which nothing in the spec had actually defined yet.

## The identifier

`PTC-<major>.<minor>` — e.g. `PTC-0.1`, the only value that has ever existed. No patch component: a patch-level number implies a class of change (pure bug/typo fixes) this project doesn't have, since nothing here ships as a binary with its own release cadence independent of the spec. The regex in [`schema/capsule.schema.json`](./schema/capsule.schema.json) (`^PTC-[0-9]+\.[0-9]+$`) already enforces this shape; this document is what decides which number changes and when.

## What actually bumps the number

- **Major bump** — any change that would make an already-sealed, previously-valid capsule fail verification or be misinterpreted under the new rules; any change to a locked cryptographic primitive or key-splitting scheme (`ENCRYPTION.md` already names this as the intended trigger for its own `algorithm` field); removing a field, or changing what an existing required field means.
- **Minor bump** — a new optional field, collection convention, or capability; a new tool-level check that only warns rather than changes what's valid (e.g. the proprietary-email-format warning added to `ptc import`); normative guidance that's clarified or strengthened without changing what a previously-valid capsule means.
- **No bump at all** — prose, rationale, cross-references, Open Questions, or anything else non-normative. Most of this project's Phase 5 outreach fixes so far (the copyright-default correction, the `ACTORS.md` Creator-role note, this file's own existence) fall here: real changes worth a PR, but not changes to what `capsule.yaml` means or requires.

When a change is genuinely ambiguous between these, prefer the more conservative (higher) bump — the cost of a false "nothing changed" is a silently broken older capsule; the cost of a false "something changed" is just a bigger version number.

## The actual guarantee

**Once a capsule is sealed under a given `spec_version`, the reference tooling (`ptc`) must always be able to read, verify, and unlock it.** Read/verify/unlock support for a version, once shipped, is never removed — a major bump adds new rules for *new* capsules; it does not retire support for old ones.

This is a stronger promise than typical software semver, where a `0.x` version is understood to mean "anything can still break." That convention doesn't fit here: a real capsule might be sealed under `PTC-0.1` and then sit untouched, in cold custody, for decades before anyone tries to unlock it — there's no realistic moment for a "migrate before 1.0 ships" step to happen, because nobody is watching it closely enough for that to be a real option. The guarantee above applies starting now, at `PTC-0.1`, not deferred to some future `1.0` milestone.

What tooling *can* do: refuse to **create** a new capsule under anything but the latest `spec_version` it knows. There's no mechanism, and no reason, to let someone originate a brand-new capsule under a deliberately outdated version. A creator who wants the newest spec's guarantees for a capsule they'd already started has one real option — begin a new one, optionally chained to the old via `series.continues` (`ROADMAP.md` item 8a) — not an in-place upgrade of something already sealed. Nothing about a sealed capsule's own `capsule.yaml` ever changes after sealing, version number included.

## Where it's recorded

`spec_version` is written once, at Origination (`LIFECYCLE.md` stage 1), and frozen at sealing like the rest of `capsule.yaml`'s identity fields. Each actual bump gets one line in "Version history" below — this is the one place that tracks *version* history across the whole project, separate from each individual document's own "Status" paragraph, which tracks that document's own edit history regardless of whether it moved the version number at all.

## Open questions

- **Unknown future versions.** What should current tooling do if it encounters a `spec_version` newer than it understands — e.g. a capsule produced by a future `ptc` and later inspected by an older one? Warn and proceed read-only seems right, consistent with this project's existing posture of warning rather than hard-refusing (`ptc import`'s proprietary-email-format check), but this hasn't actually been implemented or decided at the CLI level yet.
- **Historical schema preservation.** `schema/capsule.schema.json` validates whatever the latest `spec_version` is. The first real major bump will need some way to still validate a capsule sealed under the version before it — most likely a second, frozen schema file (e.g. `schema/capsule-v0.1.schema.json`) kept alongside the current one — but with only one version ever having existed, this is a proposal, not something exercised by a real bump yet.
- **Where this lives once [`ROADMAP.md`](./ROADMAP.md) item 8c (a single, consolidated normative specification document) exists.** This document's version-history log is a reasonable interim changelog while the spec stays split across many working documents; once a single formal spec document exists, its own revision history likely subsumes this, and this file may end up folded into it rather than standing alone.

## Version history

- **`PTC-0.1`** (2026-08) — initial draft. Everything in this project's history so far has happened under this one version; nothing has bumped it yet.

## Status

New, prompted directly by a Phase 5 outreach conversation that exposed a gap: nothing in the spec actually defined what "the format" meant as a stable, citable thing, even though `capsule.yaml` had carried a `spec_version` field since the very first draft and `ENCRYPTION.md` already assumed a future bump would be the mechanism for ever changing the locked cipher choice. This document makes that implicit assumption explicit. Everything here should still be considered open to challenge per `CONTRIBUTING.md`, same as every other Phase 2 document — especially the two open questions above, neither of which has been tested against a real version bump yet.
