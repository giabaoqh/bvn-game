# BVN Native Online — UI Design System

## 1. Visual Identity & Color Tokens (`src/ui/theme.rs`)

BVN Native Online uses an anime dark-indigo + shinobi-gold + reiatsu-cyan visual language derived from classic Bleach vs Naruto 3.5 palettes, paired with high-contrast readable panels:

- **Screen Backdrops**:
  - `BG_SCREEN` (`#0A0D1A` / `srgb(0.04, 0.05, 0.10)`): Deep navy backdrop underneath BVN `title_bg` / `select_bg` textures.
  - `BG_FALLBACK_SCREEN` (`srgb(0.05, 0.04, 0.09)`): Distinct amber/crimson-tinted warning screen for `InternetFallback`.
  - `BG_PANEL` (`srgba(0.05, 0.07, 0.14, 0.94)`), `BG_PANEL_DARK` (`srgba(0.04, 0.06, 0.12, 0.88)`), `BG_OVERLAY_DIM` (`srgba(0.02, 0.03, 0.07, 0.78)`).
- **Accents**:
  - `ACCENT_GOLD` (`srgb(1.0, 0.85, 0.25)`): Active focus, P1 badge highlight, BVN headers.
  - `ACCENT_CYAN` (`srgb(0.28, 0.82, 1.0)`): Secondary online/ICE status & P2 highlight.
  - `ACCENT_GREEN` (`srgb(0.38, 0.92, 0.54)`): Connected / Ready / Excellent latency tier.
  - `ACCENT_WARN` (`srgb(0.98, 0.80, 0.35)`): Amber cautionary notices, NAT / delay notices.
  - `ACCENT_CRIMSON` (`srgb(1.0, 0.36, 0.40)`): Errors, Leave/Cancel danger controls, Poor latency tier.
  - `ACCENT_BORDER_BLUE` (`srgb(0.30, 0.52, 0.86)`): Default card and panel framing.

## 2. Typography Scale & Responsive `UiScale`

All menus are anchored on a logical **800×600** baseline and automatically scaled by `update_responsive_ui_scale` (`compute_responsive_ui_scale`):

```text
scale = min(width / 800.0, height / 600.0).clamp(0.85, 2.2)
```

| Token | Logical Size (px) | Usage |
| --- | --- | --- |
| `FONT_TITLE` | `22.0` | Screen banners, Victory headers |
| `FONT_SUBTITLE` | `18.0` | Mode titles, Versus headers |
| `FONT_HEADING` | `15.0` | Card/group headings |
| `FONT_BODY` | `13.0` | Buttons, Lobby/Select summaries |
| `FONT_SMALL` | `11.5` | Control rows, diagnostics labels, HUD net badge |
| `FONT_TINY` | `10.5` | Footer hotkeys, technical details |

Combined with `ScalingMode::AutoMin { min_width: 800.0, min_height: 600.0 }`, every preset in `RESOLUTION_PRESETS` (`800x600`, `1024x768`, `1280x720`, `1366x768`, `1600x900`, `1920x1080`, `2560x1440`) as well as `BorderlessFullscreen` and `Fullscreen` renders without overflowing containers or tiny unreadable text.

## 3. Shared Component Primitives (`src/ui/components.rs`)

- `spawn_backdrop_image`: Full-screen BVN background texture behind UI cards.
- `spawn_title_banner`: Centered title banner (`BVN Native Online`, gold underline, cyan subtitle).
- `spawn_panel_card`: Standard framed card (`BG_PANEL`, `ACCENT_BORDER_BLUE`, consistent border/padding).
- `spawn_section_header`: Highlighted uppercase section title (`LAN MULTIPLAYER`, `INTERNET MULTIPLAYER`, `SUPPORT`).
- `spawn_action_button`: Unified button (`MenuButtonRole`: `Standard`, `Primary`, `Secondary`, `Danger`, `Disabled`).
- `spawn_step_progress_bar`: Guided numbered multi-step indicator (`Step 1` -> `Step 2` -> `Step 3`) for Host & Guest Internet flows.
- `spawn_status_banner`: Centered status banner replacing raw corner labels.
- `spawn_tooltip_footer`: Bottom context hotkey legend (`W/S / Arrows: Move | Enter: Select | Esc: Back`).

## 4. Navigation, Mouse vs. Keyboard Deconfliction & Text Focus (`src/ui/navigation.rs`)

- **Hover vs. Keyboard Deconfliction**: All menus use `hover_newly_entered(hovered)` (`hovered.is_changed() && hovered.get()`) instead of polling `hovered.get()` every frame. A stationary mouse pointer never steals selection back from `W/S`/`Up/Down` keyboard navigation.
- **Wrapping Index Navigation**: `step_wrap(current, len, delta)` keeps keyboard navigation uniform across Main Menu, Multiplayer Menu, Internet screens, and Fallback screens.
- **Text Focus Guard (`UiTextFocus`)**: Whenever a Room Name, IP:Port, or STUN Server field captures text input, `UiTextFocus.active = true` suspends global `M` (mute), `-`/`=` (volume), and `[`/`]` (overlay) hotkeys cleanly. `UiTextFocus.active` resets automatically when entering or exiting screens.

## 5. Honest Network Quality Indicator (`NetworkQualityTier`)

Used in **Room Lobby** and the **In-Match Battle HUD** (`HudNetQualityBox` / `HudNetQualityText`):

| Tier | Condition | Glyph | Color |
| --- | --- | --- | --- |
| `Measuring` | RTT unknown / `None` | `[....]` | `TEXT_SECONDARY` |
| `Excellent` | `<= 35 ms` | `[||||]` | `ACCENT_GREEN` |
| `Good` | `<= 75 ms` | `[|||.]` | `ACCENT_CYAN` |
| `Fair` | `<= 140 ms` | `[||..]` | `ACCENT_WARN` |
| `Poor` | `> 140 ms` | `[|...]` | `ACCENT_CRIMSON` |

Every badge reports real measured `RTT`, transport path (`LAN UDP`, `Direct P2P`, or `Secure Virtual LAN`), fixed `Input Delay (frames)` (distinct from network RTT), and session state (`Connected`, `Syncing`, `Interrupted`, `Disconnected`). Never fabricated.
