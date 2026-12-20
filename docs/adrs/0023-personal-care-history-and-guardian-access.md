# ADR 0023: Personal care history follows the person

- Status: Accepted direction. Implementation and verification are pending.
- Date: 2026-11-30

## Context

A minor can move to another household and come under the care of a new
guardian. The guardian needs the minor's earlier care records to understand
what happened before the move, including what medicine was taken and when.

## Decision

Full personal care history follows the person. A household move, closure or
permanent deletion must leave that history available to the person in
MedTracker through their own authorised access. Preserve each record's
original date and attribution. The history remains available as care records,
independently of any export or archive of the former household.

An authorised guardian with a current effective declaration can view the
minor's full care history across households, including previous medication
administrations, recorded dose outcomes, and narrative notes. Recheck guardian
authority on each read. A former guardian whose authority has ended loses
this access. Ordinary household access continues to show only what is shared
with that household under [ADR 0014](0014-household-inventory-and-personal-care.md).

Medication stock stays with the household that owns it. Moving a person and
preserving their history leaves that stock in place. Any separately authorised
stock transfer remains governed by ADR 0014.

### Private referrals

The account holder can manage their own referrals. A minor’s current
guardian can also read and add evidence to that minor’s referrals, including
entries from a previous household. Each entry keeps its original author,
recorded name and dates. Household management and ordinary care access do
not confer this permission.

Existing mobile referral routes always use the account holder. The separate
person routes require first-party mobile OAuth and an explicit subject.
Clients must never fall back to an owner write if a server lacks those routes.
The browser checks the original account, session and person before revealing
a page again or accepting its form. Each read and update requires current
authority, including after lock waits, and a clinical audit without referral
text. A change of guardian ends access through old links and forms.

## Acceptance

Verify a move where a minor has two weeks of care history and a different
authorised guardian in the receiving household. The new guardian can read the
earlier doses and notes, ordinary household members see only the household's
shared view, and access through the former declaration ends when that authority
ends. After permanently deleting the former household, verify that the current
authorised guardian can still read the earlier doses and notes with their
original dates and attribution, without relying on an export.
