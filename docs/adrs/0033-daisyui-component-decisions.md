# ADR 0033 — Use DaisyUI defaults for web components

**Status** Accepted on 24 December 2026

[ADR 0016](0016-fresh-rust-without-legacy-compatibility.md) adopted DaisyUI.
We kept the library's component names while replacing some of their behaviour
and appearance. For example, the shared breadcrumb suppressed the native
separators and supplied its own slashes. Copying those choices across screens
turned incidental styling into a convention.

Use DaisyUI's native components and documented variants. MedTracker owns the
brand, palettes, semantic theme tokens and page composition. We accept less
freedom to customise individual screens so that equivalent controls stay
consistent and benefit from upstream improvements.

An existing departure may stand where an ADR, documentation or code records
the decision. Its scope stays the same. For any new departure, the agent
must make the case and obtain explicit approval before implementation.
Review undocumented departures in stages.

For a reproducible library defect, prefer fixing the problem upstream.
Maintaining a local workaround duplicates that effort and can obscure a
later upstream fix. Assess the effect on other consumers before proposing
a change. An accessibility problem deserves the same investigation.

The [UI guide](../ui.md) records component choices and exceptions as we
agree them.
