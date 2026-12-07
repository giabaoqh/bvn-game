# BVN Native Online — CharacterSelection Scrollable Scalability & Viewport Design

Design and verification record for scaling `CharacterSelection` from `16` -> `28` native variants (`31` total selectable slots including `3` Random cards) across `800×600` to `2560×1440`.

---

## 1. Root Cause of `16`-Variant Grid Overflow

Prior to Phase 6A-4.2, `setup_character_selection` ([src/ui/menus.rs](../src/ui/menus.rs)) spawned a flat `FlexWrap::Wrap` container without flex bounds (`min_height: 0.0`, `flex_grow: 1.0`) or vertical scrolling, using `154px` wide cards (`8` rows at `800×600`, totaling ~`1000px` height) — overflowing both `P1/P2` Preview cards and the Footer Legend on `800×600` and `1280×720`.

---

## 2. Implemented Solution ([src/ui/menus.rs](../src/ui/menus.rs))

- Wrapped the card grid inside `CharSelectScrollContainer` (`flex_grow: 1.0`, `flex_shrink: 1.0`, `min_height: Val::Px(0.0)`, `overflow: Overflow::scroll_y()`, `ScrollPosition::default()`).
- Compacted card dimensions to `134px` width (`48×36px` portrait thumbnail, `10px` font) so `5` cards per row fit cleanly at `800×600` and `8–9` cards per row fit at `1280×720`.
- Added dual navigation inside `update_character_selection`:
  1. **`MouseWheel` scrolling** (`MouseScrollUnit::Line * 42.0` / `Pixel`) clamped to `[0, content_size.y - size.y]`.
  2. **Keyboard cursor auto-scroll**: moving P1 (`A/D/W/S`) or P2 (`Arrow` keys) automatically adjusts `ScrollPosition::y` so the focused card row stays completely inside the viewport.
- Preserved `select.xml` / `salect.xml` roles (`RootGrid`, `DualListed`, `SubmenuOnly`, `LegacyOldVariant`) with `Random` filtered strictly to `RootGrid | DualListed`, verified headless in `MenuSelectionSession` (`31` slots) and in live Release Wayland boot.
