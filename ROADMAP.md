# Ascension DAW — Roadmap

## Architecture

```
┌─────────────────────────────────────────────────┐
│                    egui UI                       │
│  ┌──────────┐ ┌──────────┐ ┌────────────────┐  │
│  │ Timeline │ │  Mixer   │ │ Plugin Browser  │  │
│  └──────────┘ └──────────┘ └────────────────┘  │
├─────────────────────────────────────────────────┤
│                 Engine (audio thread)            │
│  ┌──────────┐ ┌──────────┐ ┌────────────────┐  │
│  │ Scheduler│ │  Graph   │ │  Plugin Host   │  │
│  └──────────┘ └──────────┘ └────────────────┘  │
├─────────────────────────────────────────────────┤
│                 Backend                          │
│  ┌──────────┐ ┌──────────┐ ┌────────────────┐  │
│  │  cpal    │ │  midir   │ │  hound/symph   │  │
│  │(audio I/O│ │  (MIDI)  │ │  (file I/O)    │  │
│  └──────────┘ └──────────┘ └────────────────┘  │
└─────────────────────────────────────────────────┘
```

## Phases

### Phase 1 — Engine Core (week 1-2)
- [x] Audio I/O via cpal (DONE)
- [ ] Audio graph: nodes, connections, processing chain
- [ ] Real-time safe allocator (bump/pool)
- [ ] Transport: play/stop/pause, sample-accurate position
- [ ] MIDI input via midir
- [ ] Basic mixer: gain, pan per channel
- **Crates**: cpal, midir, fundsp, basedrop, triple_buffer

### Phase 2 — Plugin Host (week 3-4)
- [ ] LV2 host (rust-lv2)
- [ ] VST3 host (nih-plug or raw)
- [ ] CLAP host (clap-sys)
- [ ] Plugin scanner + blacklist
- [ ] Parameter automation
- [ ] Preset save/load
- **Crates**: rust-lv2, nih-plug, clap-sys, serde, ron

### Phase 3 — GUI Foundation (week 5-6)
- [ ] egui + wgpu window
- [ ] Ascension theme (pink/purple dark)
- [ ] Transport bar (play, stop, record, tempo, time display)
- [ ] Track list panel
- [ ] Timeline / arrange view
- [ ] Mixer panel
- [ ] Plugin browser
- **Crates**: egui, egui-wgpu, egui-winit, wgpu, winit

### Phase 4 — Arrangement (week 7-8)
- [ ] Tracks: audio, MIDI, instrument, group, send
- [ ] Clips/items on timeline
- [ ] Clip editing: trim, split, move, duplicate
- [ ] Automation lanes
- [ ] Zoom, scroll, time selection
- [ ] Project file format (.asdawn)
- **Crates**: serde, ron, uuid

### Phase 5 — Production Features (week 9-12)
- [ ] Recording (audio + MIDI)
- [ ] Punch in/out
- [ ] Metronome
- [ ] Render/export (WAV, MP3, FLAC)
- [ ] Undo/redo system
- [ ] Keyboard shortcuts
- [ ] CPU meter, performance monitoring

### Phase 6 — Polish (ongoing)
- [ ] Latency compensation (PDC)
- [ ] Freeze/render tracks
- [ ] Sidechain routing
- [ ] Time-stretching
- [ ] Quantize, groove
- [ ] Scripting API (Lua or Rust)

## Reference DAWs
| Project | Lang | Stars | What to steal |
|---|---|---|---|
| Meadowlark | Rust | 1.4k | Audio graph, plugin hosting, egui UI |
| REAPER | C++ | - | Routing matrix, track architecture, API design |
| Ardour | C++ | - | Plugin management, session format, JACK integration |
| BespokeSynth | C++ | 4k | Modular graph, real-time patching UI |
| Tracktion Engine | C++ | - | Clip/track model, timeline editing |

## Dev Tooling
| Tool | Purpose |
|---|---|
| `cargo` / `rustc` | Build system |
| `lsp` (rust-analyzer) | Code intelligence |
| `browser` (headless Chrome) | UI testing, screenshots |
| `import` (ImageMagick) | Visual verification |
| `git` | Version control |
| `cargo watch` | Auto-rebuild on changes |
| `cargo flamegraph` | Performance profiling |
| `valgrind` / `heaptrack` | Memory analysis |
| `pw-top` | Real-time audio monitoring |

## Subagents for Phase 2+
| Agent | Role |
|---|---|
| `EngineCore` | Audio graph, scheduling, real-time safety |
| `PluginHost` | LV2/VST3/CLAP hosting, scanning |
| `GUI-Layout` | egui theme, panels, layout |
| `Timeline` | Clip management, arrange view |
| `Mixer` | Mixer panel, routing matrix |
