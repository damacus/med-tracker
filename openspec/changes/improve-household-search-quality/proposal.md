# Proposal

## Why

A search can return twelve valid results and still miss the one the user meant. The current implementation cuts off some sources before scoring. An exact barcode competes as a secondary match. The browser also groups results by type, so its order can differ from the server's.

The maintainer chose to keep the original search after [the PostgreSQL experiment](https://github.com/damacus/med-tracker/pull/3481) and the hybrid and Tantivy trials. Those trials measured compatibility and cost. We still need independent answers for which records should appear first. This request originated in the performance thread with no separate issue supplied.

## What Changes

- Establish a labelled, reproducible search benchmark for 1,000 synthetic users with ten medications each. Model everyday use, busy periods and occasional bursts separately from data size.
- Measure the original implementation first. Compare each proposed improvement on the same queries, actors, permissions, devices and workload.
- Prioritize correct first results, especially exact identifiers and names. Track missed results, misleading suggestions, ambiguity, access and database cost per completed search.
- Keep the original PostgreSQL and Rust architecture. Test one relevance change at a time. Require independent Astra review before adoption.

## Capabilities

### New Capabilities

- `household-search-quality` defines how to judge signed-in household search, protect exact matches and verify improvements under representative use.

### Modified Capabilities

None.

## Impact

Future work touches synthetic fixtures, restricted full-boot tests, the existing search model, and potentially browser ordering. Preserve the HTML and JSON contracts and existing failure recovery. No implementation, benchmark run or rollout is authorized by this document alone.

Exclude replacement engines, a search projection, new private fields, real search logs, automatic substitution, treatment recommendations, changes to permissions and a system-wide capacity certification.
