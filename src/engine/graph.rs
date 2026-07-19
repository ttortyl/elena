// Real-time-safe audio processing graph.
//
// Nodes are processed in topological order. All edge buffers are
// pre-allocated — zero allocation in the audio thread.

pub trait AudioNode: Send {
    fn name(&self) -> &str;
    fn num_inputs(&self) -> usize { 0 }
    fn num_outputs(&self) -> usize { 0 }

    fn process(
        &mut self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        frames: usize,
    );

    fn handle_midi(&mut self, _note: u8, _velocity: u8, _on: bool) {}

    /// Report processing latency in samples. Override in nodes that
    /// introduce delay (e.g. delay lines, lookahead processors).
    fn latency(&self) -> usize { 0 }

    /// Downcast to concrete type. Override in nodes that need external access.
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any { unimplemented!() }
}

#[derive(Debug, Clone, Copy)]
struct Edge {
    from_node: usize,
    from_port: usize,
    to_node: usize,
    to_port: usize,
}

pub struct Graph<const MAX_NODES: usize, const MAX_EDGES: usize> {
    nodes: Vec<Box<dyn AudioNode>>,
    edges: Vec<Edge>,
    topo_order: Vec<usize>,
    edge_bufs: Box<[[f32; 256]; MAX_EDGES]>,
    /// Scratch buffer for unconnected output ports.
    scratch: Box<[f32; 256]>,
    /// Cumulative latency (samples) for each node, computed during topo_sort.
    node_latencies: Vec<usize>,
    dirty: bool,
}

impl<const MAX_NODES: usize, const MAX_EDGES: usize> Default for Graph<MAX_NODES, MAX_EDGES> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const MAX_NODES: usize, const MAX_EDGES: usize> Graph<MAX_NODES, MAX_EDGES> {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            topo_order: Vec::new(),
            edge_bufs: Box::new([[0.0f32; 256]; MAX_EDGES]),
            scratch: Box::new([0.0f32; 256]),
            node_latencies: Vec::new(),
            dirty: false,
        }
    }

    pub fn add_node(&mut self, node: Box<dyn AudioNode>) -> usize {
        assert!(self.nodes.len() < MAX_NODES, "graph node limit");
        let idx = self.nodes.len();
        self.nodes.push(node);
        self.dirty = true;
        idx
    }

    pub fn connect(
        &mut self,
        from_node: usize,
        from_port: usize,
        to_node: usize,
        to_port: usize,
    ) {
        assert!(self.edges.len() < MAX_EDGES, "graph edge limit");
        self.edges.push(Edge { from_node, from_port, to_node, to_port });
        self.dirty = true;
    }

    /// Remove a specific edge.
    pub fn disconnect(&mut self, from_node: usize, from_port: usize, to_node: usize, to_port: usize) -> bool {
        if let Some(pos) = self.edges.iter().position(|e| {
            e.from_node == from_node && e.from_port == from_port
            && e.to_node == to_node && e.to_port == to_port
        }) {
            self.edges.remove(pos);
            self.dirty = true;
            true
        } else {
            false
        }
    }

    /// Remove a node and all edges connected to it.  Re-indexes remaining nodes.
    pub fn remove_node(&mut self, idx: usize) -> Option<Box<dyn AudioNode>> {
        if idx >= self.nodes.len() { return None; }
        let node = self.nodes.remove(idx);
        self.edges.retain(|e| e.from_node != idx && e.to_node != idx);
        // Re-index edges: nodes shifted down by 1
        for e in &mut self.edges {
            if e.from_node > idx { e.from_node -= 1; }
            if e.to_node > idx { e.to_node -= 1; }
        }
        self.dirty = true;
        Some(node)
    }
    /// Remove all nodes and edges.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.edges.clear();
        self.topo_order.clear();
        self.node_latencies.clear();
        self.dirty = false;
    }

    pub fn edge_count(&self) -> usize { self.edges.len() }
    fn topo_sort(&mut self) {
        let n = self.nodes.len();
        let mut in_degree = vec![0usize; n];
        for e in &self.edges {
            in_degree[e.to_node] += 1;
        }
        let mut queue: Vec<usize> = (0..n).filter(|&i| in_degree[i] == 0).collect();
        self.topo_order.clear();
        while let Some(u) = queue.pop() {
            self.topo_order.push(u);
            for e in &self.edges {
                if e.from_node == u {
                    in_degree[e.to_node] -= 1;
                    if in_degree[e.to_node] == 0 {
                        queue.push(e.to_node);
                    }
                }
            }
        }
        assert_eq!(self.topo_order.len(), n, "graph contains a cycle");

        // Compute cumulative per-node latency: own latency + max input latency.
        self.node_latencies.resize(n, 0);
        for &node_idx in &self.topo_order {
            let mut max_input_latency = 0usize;
            for e in &self.edges {
                if e.to_node == node_idx {
                    max_input_latency = max_input_latency.max(self.node_latencies[e.from_node]);
                }
            }
            self.node_latencies[node_idx] = self.nodes[node_idx].latency() + max_input_latency;
        }

        self.dirty = false;
    }

    pub fn process(&mut self, frames: usize, midi_events: &[(u8, u8, bool)]) {
        if self.dirty {
            self.topo_sort();
        }
        let frames = frames.min(256);

        for &(n, v, on) in midi_events {
            for node in &mut self.nodes {
                node.handle_midi(n, v, on);
            }
        }

        for e in 0..self.edges.len() {
            for s in 0..frames {
                self.edge_bufs[e][s] = 0.0;
            }
        }

        const MAX_PORTS: usize = 8;

        for &node_idx in &self.topo_order {
            let ni = self.nodes[node_idx].num_inputs().min(MAX_PORTS);
            let no = self.nodes[node_idx].num_outputs().min(MAX_PORTS);

            let mut inputs: [&[f32]; MAX_PORTS] = [&[]; MAX_PORTS];
            let mut outputs: [&mut [f32]; MAX_PORTS] = std::array::from_fn(|_| -> &mut [f32] { &mut [] });

            for (ei, e) in self.edges.iter().enumerate() {
                if e.to_node == node_idx && e.to_port < MAX_PORTS {
                    let p = self.edge_bufs[ei].as_ptr();
                    inputs[e.to_port] =
                        unsafe { std::slice::from_raw_parts(p, frames) };
                }
                if e.from_node == node_idx && e.from_port < MAX_PORTS {
                    let p = self.edge_bufs[ei].as_mut_ptr();
                    outputs[e.from_port] =
                        unsafe { std::slice::from_raw_parts_mut(p, frames) };
                }
            }

            // Redirect unconnected output ports to scratch buffer.
            let scratch_ptr = self.scratch.as_mut_ptr();
            for output in outputs.iter_mut().take(no) {
                if output.is_empty() {
                    *output =
                        unsafe { std::slice::from_raw_parts_mut(scratch_ptr, frames) };
                }
            }

            self.nodes[node_idx].process(&inputs[..ni], &mut outputs[..no], frames);
        }
    }

    /// Read the contents of an edge buffer into `dest`.
    pub fn read_edge(&self, edge_idx: usize, dest: &mut [f32], frames: usize) {
        let frames = frames.min(256);
        dest[..frames].copy_from_slice(&self.edge_bufs[edge_idx][..frames]);
    }

    pub fn node_mut(&mut self, idx: usize) -> Option<&mut Box<dyn AudioNode>> {
        self.nodes.get_mut(idx)
    }



    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    pub fn node(&self, idx: usize) -> Option<&dyn AudioNode> {
        self.nodes.get(idx).map(|b| &**b)
    }

    /// Cumulative latency (samples) for a node: its own `latency()` plus the
    /// maximum input-path latency. Computed during `topo_sort`.
    pub fn node_latency(&self, idx: usize) -> usize {
        self.node_latencies.get(idx).copied().unwrap_or(0)
    }

    /// Latency of the source node for a given edge. Useful for aligning
    /// mixer tracks that receive separate edge outputs.
    pub fn edge_source_latency(&self, edge_idx: usize) -> usize {
        self.edges.get(edge_idx)
            .map(|e| self.node_latency(e.from_node))
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ConstantNode(f32);
    impl AudioNode for ConstantNode {
        fn name(&self) -> &str { "constant" }
        fn num_outputs(&self) -> usize { 1 }
        fn process(&mut self, _i: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
            for s in 0..frames {
                outputs[0][s] = self.0;
            }
        }
    }


    struct PassthroughNode;
    impl AudioNode for PassthroughNode {
        fn name(&self) -> &str { "passthrough" }
        fn num_inputs(&self) -> usize { 1 }
        fn num_outputs(&self) -> usize { 1 }
        fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
            outputs[0][..frames].copy_from_slice(&inputs[0][..frames]);
        }
    }

    #[test]
    fn test_empty_graph() {
        let mut g = Graph::<4, 8>::new();
        g.process(64, &[]);
    }

    #[test]
    fn test_source_node_no_panic() {
        let mut g = Graph::<4, 8>::new();
        g.add_node(Box::new(ConstantNode(0.5)));
        g.process(64, &[]);
    }

    #[test]
    fn test_passthrough_chain() {
        let mut g = Graph::<4, 8>::new();
        let n0 = g.add_node(Box::new(ConstantNode(1.0)));
        let n1 = g.add_node(Box::new(PassthroughNode));
        g.connect(n0, 0, n1, 0);
        g.process(64, &[]);
        let mut buf = [0.0f32; 64];
        g.read_edge(0, &mut buf, 64);
        assert!((buf[0] - 1.0).abs() < 0.001, "expected 1.0, got {}", buf[0]);
    }

    #[test]
    #[should_panic(expected = "cycle")]
    fn test_cycle_detection() {
        let mut g = Graph::<4, 8>::new();
        let n0 = g.add_node(Box::new(PassthroughNode));
        let n1 = g.add_node(Box::new(PassthroughNode));
        g.connect(n0, 0, n1, 0);
        g.connect(n1, 0, n0, 0);
        g.topo_sort();
    }

    struct LatentNode(usize);
    impl AudioNode for LatentNode {
        fn name(&self) -> &str { "latent" }
        fn num_inputs(&self) -> usize { 1 }
        fn num_outputs(&self) -> usize { 1 }
        fn latency(&self) -> usize { self.0 }
        fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
            outputs[0][..frames].copy_from_slice(&inputs[0][..frames]);
        }
    }

    #[test]
    fn test_node_latency_propagation() {
        let mut g = Graph::<4, 8>::new();
        let n0 = g.add_node(Box::new(ConstantNode(1.0)));
        let n1 = g.add_node(Box::new(LatentNode(42)));
        let n2 = g.add_node(Box::new(PassthroughNode));
        g.connect(n0, 0, n1, 0);
        g.connect(n1, 0, n2, 0);
        g.process(64, &[]);
        assert_eq!(g.node_latency(n0), 0, "constant node has no latency");
        assert_eq!(g.node_latency(n1), 42, "latent node has 42 sample latency");
        assert_eq!(g.node_latency(n2), 42, "passthrough inherits 42 from latent node");
        assert_eq!(g.edge_source_latency(1), 42, "edge 1 source is latent node");
    }

    #[test]
    fn test_latency_max_path() {
        // Two paths to n3: n0→n1→n3 (10+20=30) and n0→n2→n3 (50+0=50).
        // n3 should take the max (50) not the sum of all inputs.
        let mut g = Graph::<5, 8>::new();
        let n0 = g.add_node(Box::new(ConstantNode(1.0)));
        let n1 = g.add_node(Box::new(LatentNode(10)));
        let n2 = g.add_node(Box::new(LatentNode(50)));
        let n3 = g.add_node(Box::new(PassthroughNode));
        g.connect(n0, 0, n1, 0);
        g.connect(n0, 0, n2, 0);
        g.connect(n1, 0, n3, 0);
        g.connect(n2, 0, n3, 0);
        g.process(64, &[]);
        assert_eq!(g.node_latency(n1), 10);
        assert_eq!(g.node_latency(n2), 50);
        assert_eq!(g.node_latency(n3), 50, "n3 takes max input path (50)");
    }
}
