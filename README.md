# bergraph

[![crates.io](https://img.shields.io/crates/v/bergraph.svg)](https://crates.io/crates/bergraph)
[![docs.rs](https://docs.rs/bergraph/badge.svg)](https://docs.rs/bergraph)
[![CI](https://github.com/Berack96/bergraph/actions/workflows/pr.yml/badge.svg)](https://github.com/Berack96/bergraph/actions/workflows/pr.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A graph library for Rust focused on memory efficiency, interchangeable edge storages, and fast graph algorithms.

## Features

- **Interchangeable edge storages**: pick between dynamic adjacency lists, fixed-degree lists, dense adjacency matrices, or immutable Compressed Sparse Row (CSR) layouts without changing algorithm code.
- **Compact vertex and edge IDs**: generic over unsigned integer IDs (`u8`, `u16`, `u32`, `u64`, `u128`, `usize`; defaults to `u32`).
- **Zero-copy filtered views**: run any algorithm over vertex/edge subgraphs via [`GraphFilteredView`](https://docs.rs/bergraph/latest/bergraph/graph_view/struct.GraphFilteredView.html) without cloning the graph.
- **Reusable scratch buffers**: pass [`SearchBuffers`](https://docs.rs/bergraph/latest/bergraph/graph_visit/struct.SearchBuffers.html) (weighted searches) or [`BfsBuffers`](https://docs.rs/bergraph/latest/bergraph/graph_visit/struct.BfsBuffers.html) (breadth-first visits) across repeated queries to avoid per-visit allocations.
- **Optional serialization**: opt-in `serde` support for graphs, IDs, and storages.

## Installation

Requires Rust 1.85+ (edition 2024).

```bash
cargo add bergraph
```

To enable serialization and deserialization with `serde`:

```bash
cargo add bergraph --features serde
```

## Quick Start

```rust
use bergraph::{
    GraphBuilder,
    graph_edges::GraphEdgeStorageDirectedMut,
    graph_visit::Dijkstra,
};

let mut graph = GraphBuilder::<&str, f64>::new().build();
let a = graph.add_vertex("a");
let b = graph.add_vertex("b");
graph.edges_mut().add_edge_directed(a, b, 2.5);

let shortest = Dijkstra::new(b)
    .visit(&graph, a, |edge| *edge.data)
    .unwrap();
assert_eq!(shortest, Some((vec![a, b], 2.5)));
```

## Edge Storages

All storages live in `bergraph::graph_edges` and are constructed via `GraphBuilder`:

| Storage | Mutable | Directionality | Best for | Builder method |
| --- | --- | --- | --- | --- |
| `AdjList<E, I>` | Yes | Directed & undirected | General-purpose sparse graphs (default) | `.build()` / `.into_adjlist()` |
| `AdjListFixed<E, I, N>` | Yes | Directed & undirected | Sparse graphs with bounded out-degree `N` | `.into_adjlist_fixed_max_degree::<N>()` |
| `AdjMatrix<E, I>` | Yes | Directed & undirected | Dense graphs needing `O(1)` edge lookup | `.into_matrix()` |
| `AdjCsr<E, I, EI>` | No | Directed or undirected | Static graphs prioritizing cache locality and low memory | `.build_csr_directed()` / `.build_csr_undirected()` |

### Static CSR with a compact vertex ID

```rust
use bergraph::{
    GraphBuilder, VertexId,
    graph_edges::AdjCsr,
    graph_view::GraphView,
};

let edges = [
    (VertexId::new(0), VertexId::new(1), 1.0_f32),
    (VertexId::new(1), VertexId::new(2), 2.0_f32),
];
let (graph, _edge_ids): (bergraph::Graph<&str, AdjCsr<f32, u16>>, _) =
    GraphBuilder::<&str, f32, u16>::new_with_id()
        .with_vertices(vec!["a", "b", "c"])
        .build_csr_directed(&edges)
        .unwrap();

assert_eq!(graph.len(), 3);
```

## Filtered Views

Algorithms run against the `GraphView` trait, so you can restrict traversal to any vertex and edge predicate without copying data:

```rust
use bergraph::{
    GraphBuilder,
    graph_edges::GraphEdgeStorageMut,
    graph_visit::Bfs,
};

let mut graph = GraphBuilder::<&str, f64>::new().build();
let a = graph.add_vertex("a");
let b = graph.add_vertex("b");
let c = graph.add_vertex("c");
graph.edges_mut().add_edge(a, b, 1.0);
graph.edges_mut().add_edge(b, c, 10.0);

let view = graph.filtered_view(|_, _| true, |edge| *edge.data <= 5.0);
let reached = Bfs.visit(&view, a).unwrap();
assert_eq!(reached, vec![a, b]);
```

## Bounded Local Queries

`Bfs::visit_within` stops at a maximum depth or at the first vertex the callback accepts. A reused `BfsBuffers` is not cleared between queries, so on sparse storages a query costs only the vertices and edges it scans, whatever the graph size (`AdjMatrix` scans a full row per vertex):

```rust
use bergraph::{
    GraphBuilder,
    graph_edges::GraphEdgeStorageMut,
    graph_visit::{Bfs, BfsBuffers},
};

let mut graph = GraphBuilder::<&str, ()>::new().build();
let plain = graph.add_vertex("plain");
let forest = graph.add_vertex("forest");
graph.edges_mut().add_edge(plain, forest, ());

let mut buffers = BfsBuffers::default();
let nearest = Bfs
    .visit_within(&mut buffers, &graph, plain, 3, |cell, _depth| cell == forest)
    .unwrap();
assert_eq!(nearest, Some((forest, 1)));
```

## Algorithms

Available in `bergraph::graph_visit`:

- **Traversals & shortest paths**: `Bfs`, `BfsToAny`, `MultiSourceBfs`, `Dfs`, `Dijkstra`, `MultiSourceDijkstra`, `ShortestPathTree`, `AStar`, `BellmanFord`, `AllSimplePaths`, `TransitiveClosure`.
- **Structure & connectivity**: `ConnectedComponents`, `StronglyConnectedComponents`, `BiconnectedComponents`, `ArticulationPoints`, `Bridges`, `CycleDetection`, `TopologicalSort`, `Bipartite`, `EulerianTrail`.
- **Flows, spanning trees & metrics**: `MinimumSpanningTree`, `MaxFlow` (and `MinCutEdges`), `BetweennessCentrality`, `Eccentricity`, `PriorityFlood`.

## Feature Flags

- `serde`: derives `Serialize` and `Deserialize` on `Graph`, `VertexId`, `EdgeId`, and the edge storages (powered by `bergraph-derive`), with structural validation on CSR deserialization.

## Benchmarks

Benchmarks use [`divan`](https://crates.io/crates/divan):

```bash
cargo bench --bench graph_bench
```

## License

Licensed under the [MIT License](LICENSE).
