## Why

The signed-in ten-update episode GET uses 78 instrumented operations at b1c34ba98. Its two independent setups, admission, roster and platform account for 32 before the clinical read. The request counter alone cannot show transport, lock or pool costs.

## What Changes

- Compare an isolated episode read path with the unchanged reference, aiming for 20–25 instrumented calls, 15 ms median database time and 70 ms median signed-in readiness.
- Measure actual database traffic separately and require independent safety and adoption reviews. Retain the reference if the experiment fails.
- Preserve the rendered page, clinical behaviour and all live security decisions.

## Capabilities

### New Capabilities

- `episode-read-pilot` defines evidence and safety criteria for replacing the signed-in episode GET.

### Modified Capabilities

None.

## Impact

The experiment affects a disposable checkout, local synthetic fixtures, the episode GET and its tests. Production, other routes and writes remain outside the pilot.
