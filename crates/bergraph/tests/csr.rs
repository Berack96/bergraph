use bergraph::{
    EdgeId, Graph, VertexId,
    graph_edges::{AdjCsr, CsrError, GraphEdgeStorage, GraphEdgeStorageDirected, Weighted},
    graph_view::GraphView,
    graph_visit::{
        ArticulationPoints, Bfs, Bridges, Dijkstra, MinimumSpanningTree,
        StronglyConnectedComponents,
    },
};

fn v(id: usize) -> VertexId<u32> {
    VertexId::new(id)
}

fn neighbors<S: GraphEdgeStorage<Edge = (), EdgeKey = EdgeId<u32>>>(
    csr: &S,
    vertex: usize,
) -> Vec<(usize, usize)> {
    csr.of(VertexId::new(vertex))
        .map(|edge| (edge.to.id(), edge.key.id()))
        .collect()
}

#[test]
fn builds_a_directed_graph_with_edge_ids_grouped_by_source() {
    let (csr, ids) = AdjCsr::<(), u32, u32>::directed(
        3,
        &[(v(1), v(2), ()), (v(0), v(1), ()), (v(1), v(0), ())],
    )
    .unwrap();

    assert_eq!(csr.count(), 3);
    assert_eq!(ids, vec![EdgeId::new(1), EdgeId::new(0), EdgeId::new(2)]);
    assert_eq!(neighbors(&csr, 0), vec![(1, 0)]);
    assert_eq!(neighbors(&csr, 1), vec![(2, 1), (0, 2)]);
    assert_eq!(neighbors(&csr, 2), vec![]);
    assert!(csr.has_edge(&v(1), &v(0)));
    assert_eq!(csr.get(&v(2), &v(0)), None);
    assert_eq!(csr.twin(EdgeId::new(0)), None);
}

#[test]
fn navigates_parents_and_children() {
    let (csr, _) =
        AdjCsr::<(), u32, u32>::directed(3, &[(v(0), v(2), ()), (v(1), v(2), ())]).unwrap();

    let parents: Vec<_> = csr.parents_of(v(2)).map(|edge| edge.from.id()).collect();
    assert_eq!(parents, vec![0, 1]);
    assert_eq!(csr.count_incoming(v(2)), 2);
    assert_eq!(csr.count_outgoing(v(0)), 1);
    assert_eq!(csr.children_of(v(2)).count(), 0);
}

#[test]
fn builds_an_undirected_graph_with_twin_half_edges() {
    let (csr, ids) = AdjCsr::<(), u32, u32>::undirected(
        3,
        &[(v(0), v(1), ()), (v(1), v(2), ()), (v(2), v(2), ())],
    )
    .unwrap();

    assert_eq!(csr.count(), 5);
    for (input, (from, to)) in ids.iter().zip([(0, 1), (1, 2), (2, 2)]) {
        assert!(neighbors(&csr, from).contains(&(to, input.id())));
        let twin = csr.twin(*input).unwrap();
        assert!(neighbors(&csr, to).contains(&(from, twin.id())));
        assert_eq!(csr.twin(twin), Some(*input));
    }
    // The self-loop is a single half-edge, its own twin.
    assert_eq!(csr.twin(ids[2]), Some(ids[2]));
}

#[test]
fn uses_separate_vertex_and_edge_index_types() {
    let (csr, ids) =
        AdjCsr::<(), u16, u32>::directed(2, &[(VertexId::new(0), VertexId::new(1), ())]).unwrap();

    let edge = csr.of(VertexId::new(0)).next().unwrap();
    assert_eq!((edge.to.id(), edge.key), (1, ids[0]));
}

#[test]
fn has_no_edges_on_a_vertex_outside_the_graph() {
    let (csr, _) = AdjCsr::<(), u32, u32>::directed(1, &[(v(0), v(0), ())]).unwrap();

    assert_eq!(csr.of(v(1)).count(), 0);
    assert_eq!(csr.count_of(v(1)), 0);
    assert!(!csr.has_edge(&v(1), &v(0)));
}

#[test]
fn lists_all_edges_in_edge_id_order() {
    let (csr, _) = AdjCsr::<(), u32, u32>::undirected(
        3,
        &[(v(2), v(0), ()), (v(1), v(0), ()), (v(1), v(1), ())],
    )
    .unwrap();

    let keys: Vec<_> = csr.all().map(|edge| edge.key.id()).collect();
    assert_eq!(keys, (0..csr.count()).collect::<Vec<_>>());
    // Undirected: the parents follow the order of the vertex's own edges.
    let parents: Vec<_> = csr.parents_of(v(0)).map(|edge| edge.from.id()).collect();
    assert_eq!(parents, vec![2, 1]);
}

#[test]
fn lists_parents_with_the_key_of_the_incoming_edge() {
    let edges = [
        (v(3), v(1), ()),
        (v(0), v(1), ()),
        (v(1), v(1), ()),
        (v(3), v(0), ()),
    ];
    let (directed, _) = AdjCsr::<(), u32, u32>::directed(4, &edges).unwrap();
    let (undirected, _) = AdjCsr::<(), u32, u32>::undirected(4, &edges).unwrap();

    for csr in [&directed, &undirected] {
        for id in 0..4 {
            let mut fast: Vec<_> = csr
                .parents_of(v(id))
                .map(|e| (e.from, e.to, e.key))
                .collect();
            let mut scan: Vec<_> = csr
                .all()
                .filter(|e| e.to == v(id))
                .map(|e| (e.from, e.to, e.key))
                .collect();
            fast.sort();
            scan.sort();
            assert_eq!(fast, scan);
            assert_eq!(csr.count_incoming(v(id)), scan.len());
        }
    }
}

#[test]
fn builds_an_empty_graph() {
    let (csr, ids) = AdjCsr::<(), u32, u32>::directed(0, &[]).unwrap();

    assert_eq!(csr.count(), 0);
    assert_eq!(csr.all().count(), 0);
    assert!(ids.is_empty());
}

#[test]
fn runs_the_visits_on_a_graph_over_a_csr() {
    let (csr, _) =
        AdjCsr::<(), u32, u32>::undirected(3, &[(v(0), v(1), ()), (v(1), v(2), ())]).unwrap();
    let graph = Graph::new(vec!["a", "b", "c"], csr);

    assert_eq!(graph.len(), 3);
    assert_eq!(Bfs.visit(&graph, v(2)).unwrap(), vec![v(2), v(1), v(0)]);
    let view = graph.filtered_view(|_, name: &&str| *name != "b", |_| true);
    assert_eq!(Bfs.visit(&view, v(2)).unwrap(), vec![v(2)]);
}

#[test]
fn runs_dijkstra_with_costs_indexed_by_edge_id() {
    let (csr, ids) = AdjCsr::<(), u32, u32>::directed(
        3,
        &[(v(0), v(1), ()), (v(1), v(2), ()), (v(0), v(2), ())],
    )
    .unwrap();
    let graph = Graph::new(vec!["a", "b", "c"], csr);
    let mut costs = vec![0.0; graph.edges().count()];
    for (id, cost) in ids.iter().zip([1.0, 1.0, 5.0]) {
        costs[id.id()] = cost;
    }

    let shortest = Dijkstra::new(v(2)).visit(&graph, v(0), |edge| costs[edge.key.id()]);
    assert_eq!(shortest.unwrap(), Some((vec![v(0), v(1), v(2)], 2.0)));
}

#[test]
fn filters_csr_edges_by_edge_id() {
    let (csr, ids) =
        AdjCsr::<(), u32, u32>::undirected(3, &[(v(0), v(1), ()), (v(1), v(2), ())]).unwrap();
    let graph = Graph::new(vec!["a", "b", "c"], csr);
    let closed = graph.edges().twin(ids[1]).unwrap();

    let view = graph.filtered_view(|_, _| true, |edge| edge.key != ids[1] && edge.key != closed);
    assert_eq!(Bfs.visit(&view, v(0)).unwrap(), vec![v(0), v(1)]);
    assert!(!view.edges().has_edge(&v(1), &v(2)));
}

#[test]
fn builds_edges_on_the_highest_vertex_id() {
    let (csr, _) =
        AdjCsr::<(), u8, u32>::directed(255, &[(VertexId::new(254), VertexId::new(0), ())])
            .unwrap();

    let edge = csr.of(VertexId::new(254)).next().unwrap();
    assert_eq!(edge.to.id(), 0);
}

#[test]
fn rejects_a_vertex_count_above_the_vertex_id_range() {
    assert_eq!(AdjCsr::<(), u8, u32>::directed(255, &[]).err(), None);
    assert_eq!(
        AdjCsr::<(), u8, u32>::directed(256, &[]).err(),
        Some(CsrError::TooManyVertices)
    );
}

#[test]
fn counts_an_undirected_self_loop_as_one_half_edge() {
    let edges = vec![(v(0), v(0), ()); 255];

    assert_eq!(AdjCsr::<(), u32, u8>::undirected(1, &edges).err(), None);
}

#[test]
fn rejects_an_edge_count_above_the_edge_index_range() {
    let edges = vec![(v(0), v(1), ()); 255];
    assert_eq!(AdjCsr::<(), u32, u8>::directed(2, &edges).err(), None);

    let edges = vec![(v(0), v(1), ()); 128];
    assert_eq!(
        AdjCsr::<(), u32, u8>::undirected(2, &edges).err(),
        Some(CsrError::TooManyEdges)
    );
}

#[test]
fn rejects_an_endpoint_outside_the_vertices() {
    assert_eq!(
        AdjCsr::<(), u32, u32>::directed(2, &[(v(0), v(2), ())]).err(),
        Some(CsrError::VertexOutOfRange)
    );
}

#[test]
fn finds_bridges_and_articulation_points_on_an_undirected_csr() {
    // Triangle 0-1-2 with a tail 2-3: 2-3 is the only bridge, 2 the only cut vertex.
    let edges = [
        (v(0), v(1), ()),
        (v(1), v(2), ()),
        (v(2), v(0), ()),
        (v(2), v(3), ()),
    ];
    let (csr, _) = AdjCsr::<(), u32, u32>::undirected(4, &edges).unwrap();
    let graph = Graph::new(vec![(); 4], csr);

    let bridges = Bridges.visit(&graph);
    assert_eq!(bridges.len(), 1);
    let (from, to) = bridges[0];
    assert_eq!((from.id().min(to.id()), from.id().max(to.id())), (2, 3));
    assert_eq!(ArticulationPoints.visit(&graph), vec![v(2)]);
}

#[test]
fn finds_strongly_connected_components_on_a_directed_csr() {
    let edges = [(v(0), v(1), ()), (v(1), v(0), ()), (v(1), v(2), ())];
    let (csr, _) = AdjCsr::<(), u32, u32>::directed(3, &edges).unwrap();
    let graph = Graph::new(vec![(); 3], csr);

    let mut components = StronglyConnectedComponents.visit(&graph);
    components.iter_mut().for_each(|component| component.sort());
    components.sort();
    assert_eq!(components, vec![vec![v(0), v(1)], vec![v(2)]]);
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
struct Km(f64);
impl Weighted for Km {
    fn weight(&self) -> f64 {
        self.0
    }
}

#[test]
fn stores_edge_data_shared_by_twin_half_edges() {
    let edges = [(v(0), v(1), Km(2.0)), (v(1), v(2), Km(3.0))];
    let (csr, ids) = AdjCsr::<Km>::undirected(3, &edges).unwrap();

    assert_eq!(csr.get(&v(1), &v(0)), Some(&Km(2.0)));
    assert_eq!(csr.get(&v(1), &v(2)), Some(&Km(3.0)));
    assert_eq!(csr.get(&v(0), &v(2)), None);
    let twin = csr.twin(ids[1]).unwrap();
    let edge = csr.all().find(|edge| edge.key == twin).unwrap();
    assert_eq!((edge.from, edge.to, edge.data), (v(2), v(1), &Km(3.0)));
}

#[test]
fn runs_the_weighted_visits_on_csr_edge_data() {
    let edges = [
        (v(0), v(1), Km(1.0)),
        (v(1), v(2), Km(1.0)),
        (v(0), v(2), Km(5.0)),
    ];
    let (csr, _) = AdjCsr::<Km>::undirected(3, &edges).unwrap();
    let graph = Graph::new(vec![(); 3], csr);

    assert_eq!(MinimumSpanningTree.visit(&graph).1, 2.0);
}

#[test]
fn places_each_edge_data_on_its_own_edge_from_unsorted_input() {
    let edges = [
        (v(1), v(0), Km(1.0)),
        (v(0), v(1), Km(2.0)),
        (v(0), v(1), Km(3.0)),
        (v(1), v(1), Km(4.0)),
    ];
    let (csr, ids) = AdjCsr::<Km>::directed(2, &edges).unwrap();

    for (id, (from, to, data)) in ids.iter().zip(&edges) {
        let edge = csr.all().find(|edge| edge.key == *id).unwrap();
        assert_eq!((edge.from, edge.to, edge.data), (*from, *to, data));
    }
    assert_eq!(csr.get(&v(0), &v(1)), Some(&Km(2.0)));
}

#[test]
fn directed_forward_only_supports_outgoing_and_falls_back_for_parents() {
    let edges = [
        (v(2), v(0), Km(3.0)),
        (v(0), v(1), Km(1.5)),
        (v(0), v(2), Km(2.5)),
    ];
    let (full, full_ids) = AdjCsr::<Km>::directed(3, &edges).unwrap();
    let (fwd, fwd_ids) = AdjCsr::<Km>::directed_forward_only(3, &edges).unwrap();

    assert_eq!(fwd_ids, full_ids);
    assert_eq!(fwd.count(), full.count());
    for i in 0..3 {
        let u = v(i);
        let full_out: Vec<_> = full.of(u).map(|e| (e.from, e.to, e.data, e.key)).collect();
        let fwd_out: Vec<_> = fwd.of(u).map(|e| (e.from, e.to, e.data, e.key)).collect();
        assert_eq!(fwd_out, full_out);

        let full_in: Vec<_> = full
            .parents_of(u)
            .map(|e| (e.from, e.to, e.data, e.key))
            .collect();
        let fwd_in: Vec<_> = fwd
            .parents_of(u)
            .map(|e| (e.from, e.to, e.data, e.key))
            .collect();
        assert_eq!(fwd_in, full_in);
        assert_eq!(fwd.count_incoming(u), full.count_incoming(u));
    }
}

#[test]
fn directed_from_sorted_matches_directed_and_rejects_unsorted_input() {
    // Vertex 1 has no outgoing edges, vertex 3 has no outgoing edges: tests gaps and tail fill.
    let sorted = [
        (v(0), v(2), Km(1.0)),
        (v(0), v(3), Km(2.0)),
        (v(2), v(1), Km(3.5)),
    ];
    let (expected, _) = AdjCsr::<Km>::directed(4, &sorted).unwrap();
    let fast = AdjCsr::<Km>::directed_from_sorted(4, &sorted).unwrap();
    let fast_fwd = AdjCsr::<Km>::directed_from_sorted_forward_only(4, &sorted).unwrap();

    for csr in [&fast, &fast_fwd] {
        assert_eq!(csr.count(), expected.count());
        for i in 0..4 {
            let u = v(i);
            let exp_out: Vec<_> = expected
                .of(u)
                .map(|e| (e.from, e.to, e.data, e.key))
                .collect();
            let got_out: Vec<_> = csr.of(u).map(|e| (e.from, e.to, e.data, e.key)).collect();
            assert_eq!(got_out, exp_out);

            let exp_in: Vec<_> = expected
                .parents_of(u)
                .map(|e| (e.from, e.to, e.data, e.key))
                .collect();
            let got_in: Vec<_> = csr
                .parents_of(u)
                .map(|e| (e.from, e.to, e.data, e.key))
                .collect();
            assert_eq!(got_in, exp_in);
            assert_eq!(csr.count_incoming(u), expected.count_incoming(u));
        }
    }

    let unsorted = [(v(2), v(0), ()), (v(1), v(2), ())];
    assert_eq!(
        AdjCsr::<()>::directed_from_sorted(3, &unsorted).unwrap_err(),
        CsrError::EdgesNotSorted
    );
    assert_eq!(
        AdjCsr::<()>::directed_from_sorted_forward_only(3, &unsorted).unwrap_err(),
        CsrError::EdgesNotSorted
    );

    // Builder wrappers work too.
    let graph = bergraph::GraphBuilder::<&str, Km>::new()
        .with_vertices(vec!["a", "b", "c", "d"])
        .build_csr_directed_from_sorted_forward_only::<u32>(&sorted)
        .unwrap();
    assert_eq!(graph.edges().count(), 3);
}
