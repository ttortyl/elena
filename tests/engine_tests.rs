use ascension_daw::engine::mixer::Mixer;
use ascension_daw::engine::transport::Transport;

#[test]
fn test_mixer_silence() {
    let mut mixer: Mixer<4, 2> = Mixer::new();
    mixer.clear(128);
    let mut output = vec![0.0f32; 256];
    mixer.mix_to(&mut output, 128);
    for s in &output {
        assert!((*s).abs() < 0.001);
    }
}

#[test]
fn test_transport_lifecycle() {
    let mut t = Transport::new(48000.0);
    assert!(!t.playing());
    t.play();
    assert!(t.playing());
    t.stop();
    assert!(!t.playing());
}

#[test]
fn test_midi_note_produces_audio() {
    use ascension_daw::engine::graph::{AudioNode, Graph};
    use ascension_daw::engine::nodes::SynthNode;

    struct Sink;
    impl AudioNode for Sink {
        fn name(&self) -> &str { "sink" }
        fn num_inputs(&self) -> usize { 1 }
        fn process(&mut self, _i: &[&[f32]], _o: &mut [&mut [f32]], _f: usize) {}
    }

    let mut g: Graph<4, 8> = Graph::new();
    let synth = g.add_node(Box::new(SynthNode::new(8, 48000.0)));
    let sink = g.add_node(Box::new(Sink));
    g.connect(synth, 0, sink, 0);
    g.process(512, &[(69, 100, true)]);
    let mut buf = [0.0f32; 512];
    g.read_edge(0, &mut buf, 512);
    let max = buf.iter().map(|&s| s.abs()).fold(0.0f32, f32::max);
    assert!(max > 0.001, "no audio produced, max_abs={max}");
}
