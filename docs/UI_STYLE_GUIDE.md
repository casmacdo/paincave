# PainCave UI Style Guide

## Purpose

PainCave should feel like traveling through a quiet, useful training forest rather than operating a dashboard. The interface is meditative: it directs attention to one current destination, reveals detail only when the user chooses to enter, and leaves supporting information available without competing for the foreground.

The design is informed by three qualities:

- **Apple-inspired restraint:** restrained surfaces, clear hierarchy, short copy, calm motion, and familiar controls.
- **Journey-based navigation:** the user starts with a readable overview of nearby destinations, then deliberately travels to a place for deeper interaction.
- **Purposeful quiet:** information not needed for the current action is moved to another page or opened contextually.

This is not a passive dashboard or a dense operations console. It is a personal training map.

## 1. The Attention Model

### One screen, one destination

Each route should answer one question:

- Overview: "What deserves my attention now?"
- Calendar: "Where does training fit in time?"
- Workouts: "Which session do I want to choose or inspect?"
- Trainer: "What is happening now, and what should I do next?"
- Trends: "What has changed over time?"
- Measurements: "What is my live/resting physiology saying?"
- Settings: "How should PainCave behave?"

The page heading is the destination name. The primary action is the next move. Secondary actions remain quiet until the user chooses the area.

### Progressive disclosure

Use the same reveal pattern across the app:

1. **Overview level:** current state, next action, and compact metric summaries.
2. **Destination level:** the chosen feature with useful controls and one primary focus.
3. **Detail level:** charts, inspectors, forms, or history opened only through a card, row, or explicit control.

Do not put every possible setting, chart, and action on one screen. If a feature requires attention, give it a destination.

### Travel, not tabs

Navigation should behave like travel between places:

- An Overview shortcut returns the user to the home/trunk.
- Calendar and Trainer are reachable destinations from their relevant entry points.
- Workouts expand into a library inside Calendar or the Trainer instead of becoming permanent top navigation.
- Deep pages show a quiet "Back to Overview" path near the page header.
- Returning to a known place should feel immediate and preserve context when practical.

## 2. Information Priority

The order of attention on a screen is:

1. **Current action:** start, stop, pause, take HRV, open a calendar, select a workout.
2. **Current state:** connected, planned, running, paused, completed, unavailable.
3. **Primary context:** today's session, loaded route/workout, live power, map, or chart.
4. **Supporting context:** readiness, fatigue, FTP, LTHR, small trends, and metadata.
5. **Configuration:** manual targets, filters, import/export, account, MCP, and integrations.

If a value is useful only for configuration or edge cases, it should not occupy the default live view.

### Live data

Show one dominant live value and one short supporting value:

- Power: `248 W` with `2.9 W/kg`
- Heart rate: `152 bpm`
- Cadence: `92 rpm`
- Remaining step: `01:30`
- Route: map + distance/grade

Avoid parallel telemetry blocks that compete equally. The HUD may use 3-6 high-signal cards, but the primary metric wins visually.

## 3. Page Patterns

### Overview

Overview is the trunk of the experience:

- A compact current-session card.
- Direct action cards for the few frequent paths.
- Readiness and load summaries.
- Recent work and a compact week view.
- Settings and account actions near the Overview surface, not in permanent top navigation.

The Overview should feel composed and spacious. Remove anything that the user could already find on another destination.

### Calendar

Calendar is for time and planning:

- Large, calm week/month canvas.
- Workouts available through an explicit Workouts action or expanding library.
- Details and actions open inline or through a dismissible sheet.
- Avoid a permanent sidebar that duplicates the Overview.

### Workouts

Workouts are a library, not a default Overview card:

- Search, sport/category, duration, intensity, and sort stay together.
- A card shows identity, duration, category, and one compact profile.
- Selecting a card expands it for a larger profile and clear load action.
- It should feel like opening a folder or choosing a location in the game map.

### Trainer

The trainer is a place, not a control panel:

- The workout chart is prominent for workout/ERG mode.
- The route/map is prominent for SIM mode.
- Current telemetry stays visible but compact.
- Transport controls remain stable.
- Mode controls remain small and singular.
- Manual controls appear only after entering Manual mode.
- Route/workout selection is an expanding selector that contains the next step without navigating away.

## 4. Visual Language

### Surfaces

- Page background: `--pc-bg`
- Primary card: `--pc-card`
- Inset/control area: `--pc-inset`
- Chart background: neutral, matching `--pc-bg`/`--pc-card`, never a separate warm or gray universe.
- Borders: thin and low contrast.
- Corners: 12-16 px for cards, 8-12 px for controls.
- Shadow: subtle only; hierarchy should come mostly from spacing and border.

Do not use heavy gradients, large glass panels, or decorative texture. Calm surfaces make real-time data legible.

### Color

Use color with meaning:

- Green: active, ready, positive, selected, ERG.
- Blue: river, route, neutral live mode, information.
- Amber: caution, target adjustment, warning.
- Rust/red: stop, discard, disconnected, error.
- Plum/olive: secondary categorical series.
- Muted gray: default labels and inactive controls.

Every color needs a label or shape cue for meaning. Color is never the only status indicator.

### Type

- Use system sans-serif families.
- Page title: 24-28 px.
- Card title: 16-18 px.
- KPI value: 22-28 px when primary.
- Labels: 11-12 px, uppercase where they aid grouping; otherwise sentence case.
- Body: 14-16 px.
- Supporting text: 12-13 px.

Avoid all-caps paragraphs. Let typography establish hierarchy, not repeated borders or backgrounds.

### Spacing

- Base gap: 8 px.
- Card gap: 12-16 px.
- Section spacing: 20-24 px.
- Page padding: 20 px desktop, 12 px mobile.
- Cards should breathe; dense controls should be grouped, not scattered.

Touch targets: at least 44 px for primary mobile actions. Secondary compact controls may remain 32-36 px on desktop.

## 5. Controls

### Buttons

- One primary button per current decision.
- Secondary buttons open, return, or configure.
- Destructive actions use rust/red and confirmation.
- Never use a separate page for an action that can be a clear inline reveal.

### Selectors

Use segmented controls only for a small, mutually exclusive set:

- ERG / SIM / Manual
- 30 / 42 / 90 / 180 / 365 days
- FR / EN inside Settings

For larger choice sets, use a select or expanding library.

### Expansion

Expansion is a destination shift, even when it stays on the page:

- Animate 120-180 ms.
- Introduce one row of filters first.
- Expand the chosen card or section, not every card.
- Dimming or collapsing neighbors is allowed if it makes the chosen content clearly dominant.
- Preserve context so users can close and return.

### Manual mode

Manual controls are exceptional:

- Hidden by default.
- Entered explicitly.
- Include only the inputs needed for the active manual target.
- "Return to automatic" is always visible.
- Switching to ERG or SIM exits manual mode and restores normal structured behavior.

## 6. Charts and Maps

### Workout charts

- The workout profile is the main visual in workout/ERG mode.
- Compact cards show only enough profile context to compare.
- Expanded charts show exact values, current position, target, and next step.
- Grid lines should be low contrast.
- Axis text should remain legible but subordinate.

### Maps

- The map becomes the primary surface in SIM mode.
- The map remains available once a route is loaded, including after switching modes.
- The route card should show route name, mode, loop state, distance, elevation/grade only when relevant.
- Basemap and route controls should be accessible without clutter.

### Time

Do not show elapsed time as a default KPI unless it is necessary:

- Structured workouts emphasize remaining step time.
- Open-ended routes emphasize live power, distance, grade, and map state.
- Time appears when the user starts or inspects it.

## 7. Localization

- `fr-CA` is primary.
- English is complete and available in Settings.
- Labels should describe actions clearly.
- Avoid internal names such as FTP, W/kg, TSS, CTL, ATL, and TSB without context unless the athlete-facing page explicitly defines or uses them.
- Keep the user in French, without untranslated UI literals.

## 8. Motion

Motion should explain travel:

- Page/header transitions: 120-180 ms.
- Expand/collapse: 140-180 ms.
- Hover: 100-140 ms.
- Map/chart updates: immediately, at live cadence.
- No bounce, spring, or decorative parallax.

For reduced-motion preferences, remove positional transforms and keep opacity/color changes only.

## 9. Accessibility

- Preserve visible focus states.
- Use semantic buttons for actions.
- Use `aria-expanded` for expanded areas.
- Never convey state with color alone.
- Charts/maps need text summaries and hover/focus values.
- Touch targets are 44 px minimum on mobile.
- `prefers-reduced-motion` must be respected.
- Remain readable at 320 px width.

## 10. Page Audit Checklist

Before shipping a UI change, verify:

- Does this page have one clear primary question/action?
- Could any information move to a destination instead of staying on the trunk?
- Is the chosen destination obvious without a permanent nav bar?
- Can the user return to Overview in one action?
- Are filters visible only when they are useful?
- Do workout and route selections auto-load, or does the page add an unnecessary extra step?
- Is manual configuration hidden until manual mode is chosen?
- Does SIM reveal the map and ERG reveal the workout profile?
- Does switching modes preserve route/workout state?
- Is elapsed time absent unless requested or essential?
- Is every French label translated into English?
- Does the page stay elegant at desktop and mobile widths?
