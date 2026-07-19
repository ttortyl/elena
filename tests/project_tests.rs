use ascension_daw::project::{PluginDef, Project, TrackDef};

#[test]
fn test_project_save_load_roundtrip() {
    let path = "/tmp/test_project.asdawn";

    // Build project: 2 tracks, 1 plugin
    let mut proj = Project::new(128.0);
    proj.tracks.push(TrackDef {
        name: "Synth Lead".into(),
        gain: 0.8,
        pan: 0.0,
        muted: false,
        solo: false,
        track_type: "audio".into(),
        plugin_index: Some(0),
        midi_channel: Some(0),
    });
    proj.tracks.push(TrackDef {
        name: "Drums".into(),
        gain: 1.0,
        pan: 0.0,
        muted: true,
        solo: false,
        track_type: "audio".into(),
        plugin_index: None,
        midi_channel: Some(9),
    });
    proj.plugins.push(PluginDef {
        format: "clap".into(),
        uri: "https://example.com/synth".into(),
        path: "/usr/lib/clap/synth.clap".into(),
        preset: None,
    });

    // Save
    proj.save(path).expect("save should succeed");

    // Load back
    let loaded = Project::load(path).expect("load should succeed");

    // Verify roundtrip
    assert_eq!(loaded.version, proj.version);
    assert!((loaded.tempo - proj.tempo).abs() < 0.001, "tempo mismatch");
    assert_eq!(loaded.tracks.len(), proj.tracks.len(), "track count mismatch");
    assert_eq!(loaded.plugins.len(), proj.plugins.len(), "plugin count mismatch");

    // Spot-check track details
    assert_eq!(loaded.tracks[0].name, "Synth Lead");
    assert!((loaded.tracks[0].gain - 0.8).abs() < 0.001);
    assert_eq!(loaded.tracks[0].muted, false);
    assert_eq!(loaded.tracks[1].name, "Drums");
    assert_eq!(loaded.tracks[1].muted, true);

    // Spot-check plugin details
    assert_eq!(loaded.plugins[0].format, "clap");

    // Clean up
    std::fs::remove_file(path).expect("cleanup should succeed");
}
