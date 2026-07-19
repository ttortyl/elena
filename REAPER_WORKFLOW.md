# REAPER 7 Workflow Guide

## Track Control Panel (TCP) Layout
- Highly customizable via **Theme Adjuster** (`Options > Themes > Theme Adjuster`)
  - Reorder track controls (e.g., pan knob placement)
  - Adjust global settings (text brightness, color strength, selection indicators)
- Right-click customization:
  - Adjust track height, change colors, add custom icons
  - Insert "Visual Track Spacers" for organization
  - Embed FX UI directly in TCP via "Show embedded UI in TCP"
- Advanced users use **WALTER** (`rtconfig.txt`) for pixel-level layout scripting
- Save layouts via **Screensets** (`View > Screensets/Layouts`)

## Mixer Console Strip Layout
- Customize using **Theme Adjuster** with layout options A/B/C
  - Show/hide FX inserts, sends, parameters
  - Adjust font sizes, label lengths, background colors
- Add FX parameters directly to mixer:
  - Enable "Show FX parameters when size permits" in mixer menu
  - Drag track width/height while holding `Ctrl` (all tracks) or `Alt` (selected tracks)
- Channel strip workflow:
  - FX parameter knobs appear when track widened
  - Build custom channel strips without plugin windows

## MIDI Editor Features
- **Snap to Pitch**: Edit notes in semitone increments for precise pitch placement
- **Grid Actions**: Move items/notes left or right to grid for rhythmic precision
- **CC Lane Enhancements**:
  - Polyphonic aftertouch editing support
  - Improved zooming capabilities for CC lanes
  - Drag-to-reorder lane functionality
  - Refined CC handle hit testing
- Performance: Significant optimization for opening/closing with many editable contexts
- Customization via `Options > Preferences > Editing Behavior > Mouse Modifiers`
- Extensions: **SWS Extension** + **ReaPack** for advanced scripts (humanization, note scaling, shape drawing)

## Routing Matrix
- Centralized signal flow grid (`View > Routing Matrix`, shortcut `Alt+R`)
- Rows = sources, Columns = destinations
- Click cell to create routing connection; filled cell = active signal flow
- Audio routing: Create sends, sidechain triggers, parallel processing chains
- MIDI routing: Route MIDI from track with items to VSTi track
- Universal tracks: Each track handles both audio/MIDI simultaneously, no type distinction
- Channel flexibility: Up to 64 internal audio channels per track
- Alternative: Drag "Route" button between tracks for quick connections

## Performance Features

| Feature | Location | Purpose |
|---|---|---|
| **Anticipative FX** | `Preferences > Audio > Buffering` | Background processing to prevent CPU spikes |
| **Track Freeze** | Track context menu | Non-destructive render to eliminate plugin CPU load |
| **Auto-Bypass** | `Project Settings > Advanced` | Bypass silent plugins below -100dB threshold |
| **Record-Arm Auto-Bypass** | Preferences (REAPER 7.35+) | Disable FX on armed tracks during recording |

- **Anticipative FX**: Uses idle CPU to process effects in small out-of-order chunks ahead of playback cursor
- **Track Freeze**: Renders track + FX to temp file; "Unfreeze" returns to editable state

## Keyboard Shortcuts (REAPER Standard)
- `Space`: Play/pause
- `Enter`: Stop
- `R`: Toggle record
- `Ctrl+Z` / `Ctrl+Shift+Z`: Undo/redo
- `1-9`: Select track 1-9
- `Alt+R`: Open Routing Matrix

## Unified Track Model
- All REAPER tracks are universal containers
- Each track supports both audio and MIDI simultaneously
- No distinction between "audio track" and "MIDI track"
- Enables flexible signal routing without track type constraints
- Up to 64 internal audio channels per track

## Sources
- REAPER User Guide (v7.x): https://www.reaper.fm/userguide.php
- "What's New in REAPER 7.0" - official changelog
- REAPER Mania YouTube tutorials (WALTER, Theme Adjuster)
- community.reaper.fm forums