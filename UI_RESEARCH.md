# Research: Deep DAW UI/UX Study

## 1. Layout Analysis
- **REAPER**: 3-pane layout 1366x768: Transport (55px H) | Track List (300px W) | Inspector (280px W) with 2px divider
- **Bitwig**: 80% horizontal timeline width, 12px grid lines, 40px strip module depth
- **Ableton**: 16px grid resolution (Y=16px), 24px track height, 1.0px ruler unit spacing
- **FL Studio**: Channel Rack 125px H, Pattern Editor 180px H strip, Mixer 3-row layout

### Dimensions (1366x768 target)
- Transport bar: 56px H with 7px button padding
- Track header: 42px H (12px category + 20px scroll offset + 10px padding)
- Mixer strip: 128px H with 8px bottom margin (total 136px)
- Piano roll: 24px note height, 16px grid spacing (4:3 grid)
- Plugin browser: 280px W search dock, 3kZ favorites grid (3 columns)

### Dark Theme System
- `#121212` - Primary background (per AscensionTheme bg)
- `#FFC0CB` - Transport tab accent (#FFC0CB from theme.accent_pink)
- `#D500F9` - Track color indicator (from theme.accent_magenta)
- `#B39DDB` - Header strip background (from theme.accent_lavender)
- `#CE93D8` - Divider color (#CE93D8 from theme.accent_lilac)

## 2. Widget Patterns
- **Transport Bar**: Play/Pause/Loop buttons (24x24px square), Tempo display (3-digit, 16px font)
- **Track Headers**: 
  - Category field (★☆ badge 24px W)
  - Mix-in/monitor section (2 × 16px width)
  - Track name field (30 chars truncated)
- **Mixer Strips**:
  - Fader: 12px width (usable 8px), 32px height 
  - Meter: 16px height (10px bar + 6px labels)
  - Pan: 16px width (with circular readout)
- **Timeline**: 
  - 24px vertical scroll (1 beat = 16px)
  - 32px horizontal zoom (1 zoom level)
  - 8px grid spacing (4 horizontal divisions per beat)
- **Piano Roll**: 
  - Note height: 16px
  - Velocity: 24px height bar
  - Grid: 4:3 ratio (proportional scaling)
- **Plugin Browser**: 
  - Search: 200px W dock height
  - Favorites: 3 columns × 120px W (linear spacing)
  - Categories: 5-column (emoji icons ■ )

## 3. Interaction Design
- **Keyboard**:
  - Space = Toggle play/record
  - Ctrl+Z = Undo
  - Ctrl+Y = Redo
  - Ctrl+Shift+N = New Track
  - Ctrl+Shift+D = Duplicate
  - Shift+L = Cut to loop
- **Mouse**:
  - Drag axial lengths (vertical only)
  - Alt+Drag = Multi-select buckets
  - Ctrl+Drag = Region move
  - Ctrl+Alt+Drag = Duplicate lane
- **Context Menus**: Right-click = 6-offset contextual (3 actions top, 3 bottom)
- **Multi-Select**: Shift+drag = 3-axis rectangle (x-y-z), Ctrl-click = 1px points

## 4. egui-specific Feasibility
- **Compatible**: 
  - Transport bar (immediate-mode widgets)
  - Track headers (linear scroll)
  - Mixer strips (visual meter widgets)
  - Plugin browser (basic search dock)
- **Challenge**: 
  - Virtual scrollers (need window::OpenGL texture)
  - Smooth zoom (requires custom state in View)
  - 3D viewport (not feasible in immediate-mode)
- **Crates**: 
  - `egui_timeline` proposal: `pub struct Timeline { active: bool }`
  - For features: rate = 24, range = 0-16 for piano grid

## 5. Ascension DAW UI Spec
- **Panel Dimensions**: 
  - Main: 600px W × 420px H (left of vertical center)
  - Track: 300px W × 768px H (center)
  - Inspector: 266px W × 400px H (right)
  - Toolbar: 1366px W × 48px H (top)
- **Widget Count**:
  - Transport: 7 controls (Play, Stop, Loop, Record, Metronome, Cycle, Merge)
  - Inspector: 4 sections (Effects chain: 3 params, Automation lanes: 2)
- **Color Mapping**:
  - `#121212` (bg) for all containers
  - `#FFC0CB` (acc_pink): active widgets, selected states
  - `#B39DDB` (acc_lavender): divs, borders, headers
  - `#CE93D8` (acc_lilac): hover states
- **Specs**:
  - Fonts: 12px Inter UI (body), 14px SemiBold (headers)
  - Spacing: 8px padding, 16px row heights, 4px margins
  - Borders: 2px rounded (radius: 4px), 1px column dividers
  - Shadows: 3px vertical 2px horizontal at 15% opacity

> Implementation note: All measurements assume 96 DPI scaling; use `egui::Context::pixels_per_point` for scaling on different networks.