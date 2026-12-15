# Access / Release Model (draft)

Phase 2 (Specification) — [`ROADMAP.md`](./ROADMAP.md) item 14: what actually satisfies each `release_policy.type` in `capsule.yaml` — e.g. what confirms an `after_death` trigger. No new file or schema; this document gives real semantic content to vocabulary `capsule.yaml` (item 8), `preservation-log.yaml`'s `release_trigger`/`unlock`/`access` event types (`INTEGRITY.md`, item 11), and the trustee quorum (`ENCRYPTION.md`, item 13) already fixed.

## What already existed

`release_policy.type` has six values (`immediate`, `fixed_date`, `after_death`, `after_death_plus_years`, `never`, `custom`), and `LIFECYCLE.md` names a **release trigger** stage (9) — "the condition specified in the release policy is met" — distinct from **unlock** (stage 10), where trustees actually reconstruct the key. `FORMAT.md` flagged, since item 8, that nothing had yet defined what satisfies each type. This document does.

## `immediate`

Trivially satisfied — there's no trigger to confirm. Per `ENCRYPTION.md`, `immediate`-release content is never encrypted in the first place, so "release" already happened at deposit, or even before. No `release_trigger` event is needed for this type.

## `fixed_date`

Satisfied the instant the current date reaches the recorded `date`. Self-evident and confirmable by literally anyone with a calendar — no attestation, no evidence, no named confirming party required. A `release_trigger` event is still worth logging (`agent` can just be `"ptc CLI v0.1"` or similar — software checking a date needs no human judgment), purely so the capsule's own history stays complete, not because there's anything to dispute.

## `after_death` and `after_death_plus_years`

The genuinely hard case, and where this document does its real work.

**Confirmation reuses the existing trustee quorum (`ENCRYPTION.md`) rather than inventing a separate mechanism.** The executor/estate representative (`ACTORS.md`) is the expected first mover: they confirm the creator's death and notify the custodian and trustees, out-of-band (letter, phone, whatever the Phase 3 custodian agreement specifies). But **their word alone doesn't unlock anything.** Each trustee is expected to independently satisfy themselves that the release condition is genuinely met before contributing their SLIP-0039 share — the same way they'd be expected to notice a coerced or fraudulent request under any other circumstance. This means fooling the release trigger requires fooling the same quorum majority already required to reconstruct the key at all, not just one executor — a meaningfully stronger defense against `THREAT_MODEL.md` #6 (coercion) than treating one logged claim as sufficient. The cost: trustees need enough context from the executor to actually judge the claim themselves, not just permission to proceed.

**Recommended (not mandated) documentation standard:** a trustworthy `release_trigger` entry in `preservation-log.yaml` should name a confirming party *and* cite at least one independent corroborating source — a death certificate reference, a published obituary, a second family member's confirmation. This is guidance for what the log entry should contain, not a new schema field this spec enforces; nothing here can verify a death actually occurred. Formalizing this into an actual requirement (what a custodian is contractually obligated to demand before honoring a trigger) is Phase 3's job (`ROADMAP.md` item 18, custodian agreement) — this document sets the bar a good implementation should clear, not one it can guarantee.

**`after_death_plus_years` needs one more piece of information:** the confirmed *date* of death, not just the fact of it, since the real release date is `(confirmed death date) + years`. The `release_trigger` entry should record that date explicitly (in `note`, e.g. `"Death confirmed 2071-03-14; release date 2121-03-14"`) so the arithmetic has something concrete to anchor to.

### Worked example

```yaml
# preservation-log.yaml
- date: "2071-04-02"
  type: release_trigger
  agent: "John Doe, executor (ACTORS.md)"
  collection: email
  outcome: "Death confirmed"
  note: "Death occurred 2071-03-14. Corroborated by death certificate (county records, ref. #4471-2071) and published obituary (Springfield Gazette, 2071-03-18). release_policy: after_death_plus_years, 50 -> release date 2121-03-14."

- date: "2071-04-05"
  type: trustee_attestation
  agent: "Priya Smith (daughter), share 1 of 3"
  outcome: "Independently confirmed death via death certificate; will contribute share when quorum is assembled at the actual release date (2121-03-14)"

- date: "2121-03-14"
  type: unlock
  agent: "Priya Smith (daughter), Alex Smith (son) — 2 of 3 quorum reached"
  outcome: "Key reconstructed; email collection decrypted"
```

## Pre-access privacy re-review

A gap distinct from everything above: all of the preceding sections are about confirming a release *trigger* fired. None of them ask whether the creator's original privacy screening (`PRIVACY.md`, `privacy-overrides.yaml`) still makes sense by the time release actually happens — potentially decades after the creator who did that screening has died. A correspondent flagged `third-party-privacy` because they were alive and hadn't consented in, say, 2026 may well still be alive in 2076; nothing in the trigger logic above ever asks that question again (Phase 5 outreach feedback, Dr. Alex Poole).

**The fix: a mandatory checkpoint between `unlock` (stage 10) and `access` (stage 11).** Once trustees have reconstructed the key and the custodian holds decrypted content, but before anyone outside the custodian/trustees actually sees it, the custodian (ideally with at least one participating trustee) does a bounded, documented check of the items `privacy-overrides.yaml` actually flagged — not a full re-screening of the whole archive, since that list is sparse by design (`PRIVACY.md`) and a custodian re-reading everything from scratch isn't realistic. For each flagged `restricted`/`third-party-privacy` item, the reviewer records a best-effort status: believed deceased, believed still living, or unknown. `data/person/people.yaml` (`FORMAT.md`), if the creator used it to record identifying details for the people a flag refers to, is exactly what makes this judgment possible at all without the reviewer having to piece together a stranger's identity from a decrypted email cold.

**Bounded, not indefinite.** A tempting default is "if the reviewer can't confirm it's safe, keep it restricted" — but applied without a limit, that can quietly turn a policy the creator meant to eventually release into a permanent one, since proving an ordinary private person has died, decades later, with real confidence, can be genuinely impossible rather than just hard. So instead: an "unknown" or "believed still living" finding triggers a **fixed additional waiting period** (the actual length is Phase 3/`CUSTODIAN_AGREEMENT.md` territory, same as fixity-check cadence; something on the order of a decade is a reasonable starting number to negotiate from) layered on top of the original release date, not an open-ended hold. Once that additional period elapses, release proceeds on schedule regardless, unless a fresh, specifically-logged concern intervenes — the system can't be allowed to freeze on an unresolvable question forever. A "believed deceased" finding needs no extra delay; release proceeds as originally scheduled.

**`never`-release items are untouched by this.** This checkpoint only ever adds caution to something that was already on its way to being released — it has no power to release something the creator explicitly marked `never`, and no power to hold something back past the bounded additional period described above.

**Logged as a `privacy_rereview` entry** in `preservation-log.yaml` (`INTEGRITY.md`) — who reviewed, which flagged items were checked, the status found for each, and the resulting effective release date if an additional hold applied.

**Named plainly: this is a mitigation, not a guarantee.** Whoever performs this check decades from now almost certainly never knew the creator or the people named in their archive, and has no reliable way to independently confirm an ordinary private person's life status. All this checkpoint guarantees is that the question gets asked, visibly and on the record, by someone with actual decryption access to judge it — not that the answer is always right.

## `never`

No trigger ever fires — procedurally or cryptographically. Matches `ENCRYPTION.md`'s per-collection key design directly: a `never`-release collection's key is simply never reconstructed, because trustees never have occasion to contribute their shares toward it. There's nothing to confirm and nothing to log, by design.

**This is also the case that costs a custodian the most for the least justification.** A collection nobody will ever read still has to be stored, replicated, and fixity-checked exactly like everything else, forever, with no eventual access to offset that cost — a real, named gap (Phase 5 outreach feedback, Dr. Alex Poole, Drexel). This document doesn't solve the funding side of that (`CUSTODIAN_AGREEMENT.md`'s Open questions), but `CUSTODY.md`'s "Voluntary deaccession, in good standing" trigger and "Last-resort disposal" section at least give a custodian an honest way out if that cost ever turns out to be unsustainable.

If a creator later wants to reverse a sealed, deposited capsule's `never` policy — a genuine change of heart, decades on — that's an exceptional case this document doesn't resolve. It would intersect with `INTEGRITY.md`'s `reseal` mechanism and would likely require an entirely new key and trustee set for that collection (the old one was deliberately never assembled), which is real, unbuilt Phase 3/4 territory. Flagged in Open questions, not designed here.

## `custom`

Deliberately unformalized. The creator's free-text `description` *is* the policy — this document can't define generic semantics for a field that exists specifically because the built-in types didn't cover some creator's actual intent. What doesn't change: whichever trigger a `custom` policy names, satisfying it should still produce a `release_trigger` log entry, for the same reason every other type gets one — a capsule has to stay self-describing enough for a custodian who's never seen it before (`THREAT_MODEL.md` #3), and an undocumented `custom` release is exactly the kind of gap that breaks that.

## What's deliberately out of scope here

- **Legal recognition of death** — jurisdictional variation, disputed deaths, missing-persons declarations after years of absence, and everything else that makes "confirm someone died" a real legal question rather than a data-entry problem. Entirely Phase 3 (`ROADMAP.md` items 16-19) territory; this document only describes what the *spec-level record* should contain, not how to resolve a legal dispute about the underlying facts.
- **A formal appeals or dispute process** if trustees disagree among themselves about whether a trigger is genuinely met. Not designed here — see Open questions.
- **Changing a sealed release policy after deposit.** Touched on under `never`, above, but applies generally: this document assumes `release_policy` is fixed by sealing, per the normal amend-loop-then-seal flow `LIFECYCLE.md` already describes.
- **Automated trigger detection** (e.g., tooling that checks obituary databases or public records on a schedule). A Phase 4 tooling question, if it's ever built at all, not a specification question.
- **Copyright in third-party-authored material once access is granted.** Confirming a release trigger and completing the pre-access privacy re-review only govern *when* and *to whom* decrypted content becomes available — not what the recipient may then lawfully do with material someone other than the creator actually wrote (an email collection is full of exactly this). That's a copyright question, not a trigger-timing one — see `DEED_OF_GIFT.md`'s "Copyright default" section.

## Open questions

- **No minimum waiting or dispute period is defined between confirmation and unlock.** A real implementation might want a safety margin (e.g., 30 days) between a logged `release_trigger` and trustees actually being permitted to unlock, to give time for a premature or fraudulent claim to be caught. Not designed here — flagged for Phase 3/4 to consider.
- **The actual length of the bounded additional-hold period in "Pre-access privacy re-review" isn't fixed here**, deliberately, same reasoning `INTEGRITY.md` already applies to fixity-check cadence — a number that should come from a real custodian agreement (`ROADMAP.md` item 18), not be guessed at in the spec.
- **Who's qualified or authorized to perform a pre-access privacy re-review isn't defined.** Same open problem `INTEGRITY.md` already flags for who may append to `preservation-log.yaml` generally — overlaps with Phase 3 custodian-agreement territory.
- **No resolution process if trustees disagree** about whether a trigger is actually met. Realistically only surfaces with real capsules and real disputes (Phase 5); premature to design a resolution process without a real case to design it against.
- **Reversing a sealed `never` (or any other) policy** isn't designed — see the `never` section above.

## Status

First pass, written during Phase 2 (Specification), addressing [`ROADMAP.md`](./ROADMAP.md) item 14. This is the document on this project most dependent on Phase 3 (Legal) work that doesn't exist yet — expect it to need real revision once an actual estate lawyer looks at it, per [`CONTRIBUTING.md`](./CONTRIBUTING.md). Amended after Phase 5 outreach feedback (Dr. Alex Poole, Drexel) to add "Pre-access privacy re-review" — a mandatory checkpoint between unlock and access that none of the original trigger-confirmation sections addressed. Amended again, same feedback, to name the `never` policy's indefinite-cost problem explicitly and point to `CUSTODY.md`'s new deaccessioning/disposal sections. Amended a third time, after reading a community email-archiving best-practices guide (Phase 5 outreach context), to name copyright in third-party-authored material as explicitly out of scope here — see `DEED_OF_GIFT.md`.
