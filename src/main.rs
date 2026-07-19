#[cfg(feature = "gui")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use ascension_daw::gui::app::DawApp;
    println!("Ascension DAW v0.1.0 (GUI)");
    DawApp::new()?.run()
}

#[cfg(not(feature = "gui"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use ascension_daw::engine::Engine;
    use ascension_daw::engine::audio_config;

    println!("Ascension DAW v0.1.0 (headless)");

    let cfg = audio_config::auto_configure();
    println!(
        "Audio: {} Hz, {} samples ({:.1} ms)",
        cfg.sample_rate, cfg.buffer_size,
        audio_config::latency_ms(cfg.buffer_size, cfg.sample_rate)
    );

    let mut engine = Engine::new()?;
    engine.start()?;
    engine.transport().lock().play();
    println!("▶ Playing...");
    std::thread::sleep(std::time::Duration::from_secs(2));
    engine.transport().lock().stop();
    println!("■ Stopped");
    Ok(())
}
