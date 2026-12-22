## 1. Identity and baseline

- [x] 1.1 Reconcile the 118-call baseline with the two setup paths and review transaction risks with Astra.
- [x] 1.2 Demonstrate a failing whole-request ceiling and cover account lockout during session lock contention.
- [x] 1.3 Consolidate post-lock account reads for the episode GET and verify denials.

## 2. Request and presentation architecture

- [x] 2.1 Map current checks, lock lifetimes and RLS to a proposed shared tenant read phase and obtain Astra review before changing boundaries.
- [x] 2.2 Test and implement safe request-local shell and detail projections, preserving session selection, consent, access and ETags.
- [x] 2.3 Test and implement setup consolidation where equivalent security is demonstrated. Document any retained boundaries and measured costs.
- [x] 2.4 Check zero, one, five and ten updates and tighten the achieved request ceiling.

## 3. Delivery

- [x] 3.1 Compare matched signed-in browser and control runs, database time and HTTP duration for each delivered change.
- [x] 3.2 Run queued full CI, review evidence and obtain independent Astra clearance for each implementation PR.
- [x] 3.3 Record the achieved count and remaining gap against 20–25 with rollback instructions.

## 4. Episode layout projections

- [x] 4.1 Demonstrate the remaining layout cost and exercise separate platform and household authority, avatar choice and consent on the GET.
- [x] 4.2 Consolidate presentation reads under tenant RLS and keep the platform decision in a separate live account scope.
- [x] 4.3 Verify the new ceiling, matched browser timings, full CI and Astra review. Record remaining costs.
