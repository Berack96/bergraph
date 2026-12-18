//! Multi-source Dijkstra visit, available for any graph, directed or undirected.

use crate::{
    edges::{EdgeView, GraphEdgeStorage},
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::{RadixSearchBuffers, SearchBuffers, VisitError, VisitResult},
};

/// Total edge weight from, and identity of, the source that reaches a vertex at the lowest cost.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DijkstraReached<I: UnsignedId> {
    /// Total edge weight from the source.
    pub distance: f64,
    /// The source reaching the vertex at the lowest cost.
    pub source: VertexId<I>,
}

/// One `(vertex, reached)` entry per vertex a multi-source Dijkstra visit reached.
pub type DijkstraReaching<I> = Vec<(VertexId<I>, DijkstraReached<I>)>;

/// Dijkstra expansion from several start vertices at once: every vertex is attributed to
/// whichever source reaches it at the lowest total edge weight, a tie going to the path whose
/// last step comes from the vertex finalized first (lower id on equal distance). With a single
/// source it gives the distances from it, e.g. the vertices within a radius when bounded.
#[derive(Debug, Clone, Copy)]
pub struct MultiSourceDijkstra {
    max_distance: f64,
}

impl MultiSourceDijkstra {
    /// Expansion that leaves unreached every vertex farther than `max_distance` from all
    /// sources; `f64::INFINITY` for no bound.
    pub fn new(max_distance: f64) -> Self {
        Self { max_distance }
    }

    /// Runs the visit, `cost` giving the non-negative weight of each edge; lists every reached
    /// vertex in the order its distance was finalized.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> f64,
    ) -> VisitResult<DijkstraReaching<S::Id>> {
        let mut order = Vec::new();
        self.run_each::<_, _, _, false>(
            &mut SearchBuffers::default(),
            view,
            sources,
            |edge, _| cost(edge),
            |v, reached| order.push((v, reached)),
        )?;
        Ok(order)
    }

    /// Same as [`visit`](Self::visit), reusing `buffers` instead of allocating new ones.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit_with<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &mut SearchBuffers<S::Id>,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> f64,
    ) -> VisitResult<DijkstraReaching<S::Id>> {
        let mut order = Vec::new();
        self.run_each::<_, _, _, true>(
            buffers,
            view,
            sources,
            |edge, _| cost(edge),
            |v, reached| order.push((v, reached)),
        )?;
        Ok(order)
    }

    /// Streams each finalized vertex into `on_reach` in the same order as [`visit`](Self::visit),
    /// avoiding the intermediate [`DijkstraReaching`] allocation.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit_each<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> f64,
        on_reach: impl FnMut(VertexId<S::Id>, DijkstraReached<S::Id>),
    ) -> VisitResult<()> {
        self.run_each::<_, _, _, false>(
            &mut SearchBuffers::default(),
            view,
            sources,
            |edge, _| cost(edge),
            on_reach,
        )
    }

    /// Same as [`visit_each`](Self::visit_each), reusing `buffers` across calls.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit_each_with<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &mut SearchBuffers<S::Id>,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> f64,
        on_reach: impl FnMut(VertexId<S::Id>, DijkstraReached<S::Id>),
    ) -> VisitResult<()> {
        self.run_each::<_, _, _, true>(buffers, view, sources, |edge, _| cost(edge), on_reach)
    }

    /// Same as [`visit`](Self::visit), passing the attributed source vertex alongside each edge
    /// to `cost`, for weighted Voronoi / source-dependent edge weights.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit_by_source<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>, VertexId<S::Id>) -> f64,
    ) -> VisitResult<DijkstraReaching<S::Id>> {
        let mut order = Vec::new();
        self.run_each::<_, _, _, false>(
            &mut SearchBuffers::default(),
            view,
            sources,
            cost,
            |v, reached| order.push((v, reached)),
        )?;
        Ok(order)
    }

    /// Same as [`visit_by_source`](Self::visit_by_source), reusing `buffers` across calls.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit_by_source_with<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &mut SearchBuffers<S::Id>,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>, VertexId<S::Id>) -> f64,
    ) -> VisitResult<DijkstraReaching<S::Id>> {
        let mut order = Vec::new();
        self.run_each::<_, _, _, true>(buffers, view, sources, cost, |v, reached| {
            order.push((v, reached));
        })?;
        Ok(order)
    }

    /// Streams each finalized vertex of [`visit_by_source`](Self::visit_by_source) into
    /// `on_reach`, avoiding the intermediate [`DijkstraReaching`] allocation.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit_by_source_each<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>, VertexId<S::Id>) -> f64,
        on_reach: impl FnMut(VertexId<S::Id>, DijkstraReached<S::Id>),
    ) -> VisitResult<()> {
        self.run_each::<_, _, _, false>(
            &mut SearchBuffers::default(),
            view,
            sources,
            cost,
            on_reach,
        )
    }

    /// Same as [`visit_by_source_each`](Self::visit_by_source_each), reusing `buffers` across
    /// calls.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit_by_source_each_with<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &mut SearchBuffers<S::Id>,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>, VertexId<S::Id>) -> f64,
        on_reach: impl FnMut(VertexId<S::Id>, DijkstraReached<S::Id>),
    ) -> VisitResult<()> {
        self.run_each::<_, _, _, true>(buffers, view, sources, cost, on_reach)
    }

    /// Multi-source Dijkstra using a monotone 64-bucket radix heap instead of a 4-ary comparison
    /// heap.
    ///
    /// Opt-in optimization for large graphs with non-negative `f64` edge weights where
    /// deterministic tie-breaking by vertex id among equal-distance vertices is not required:
    /// `push` is O(1) without heap sifting.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit_radix<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> f64,
    ) -> VisitResult<DijkstraReaching<S::Id>> {
        let mut order = Vec::new();
        self.run_radix_each::<_, _, _, false>(
            &mut RadixSearchBuffers::default(),
            view,
            sources,
            cost,
            |v, reached| order.push((v, reached)),
        )?;
        Ok(order)
    }

    /// Same as [`visit_radix`](Self::visit_radix), reusing `buffers` across calls.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit_radix_with<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &mut RadixSearchBuffers<S::Id>,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> f64,
    ) -> VisitResult<DijkstraReaching<S::Id>> {
        let mut order = Vec::new();
        self.run_radix_each::<_, _, _, true>(buffers, view, sources, cost, |v, reached| {
            order.push((v, reached));
        })?;
        Ok(order)
    }

    /// Streams each finalized vertex of [`visit_radix`](Self::visit_radix) into `on_reach`,
    /// avoiding the intermediate [`DijkstraReaching`] allocation.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit_radix_each<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> f64,
        on_reach: impl FnMut(VertexId<S::Id>, DijkstraReached<S::Id>),
    ) -> VisitResult<()> {
        self.run_radix_each::<_, _, _, false>(
            &mut RadixSearchBuffers::default(),
            view,
            sources,
            cost,
            on_reach,
        )
    }

    /// Same as [`visit_radix_each`](Self::visit_radix_each), reusing `buffers` across calls.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit_radix_each_with<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &mut RadixSearchBuffers<S::Id>,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> f64,
        on_reach: impl FnMut(VertexId<S::Id>, DijkstraReached<S::Id>),
    ) -> VisitResult<()> {
        self.run_radix_each::<_, _, _, true>(buffers, view, sources, cost, on_reach)
    }

    fn run_radix_each<
        V: 'static,
        S: GraphEdgeStorage,
        G: GraphView<V, S>,
        const TRACK_REACHED: bool,
    >(
        &self,
        buffers: &mut RadixSearchBuffers<S::Id>,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> f64,
        mut on_reach: impl FnMut(VertexId<S::Id>, DijkstraReached<S::Id>),
    ) -> VisitResult<()> {
        buffers.prepare(view.id_bound());

        for source in sources {
            if view.vertex(source).is_none() {
                return Err(VisitError::VertexNotFound);
            }
            if !buffers.distance_of(source).is_finite() {
                buffers.reach::<TRACK_REACHED>(source, 0.0, Some(source));
            }
        }

        while let Some((dist, vertex)) = buffers.heap.pop() {
            if dist > buffers.distance_of(vertex) {
                continue;
            }
            let source = buffers
                .previous_of(vertex)
                .expect("reached vertices always have a source");
            on_reach(
                vertex,
                DijkstraReached {
                    distance: dist,
                    source,
                },
            );

            for edge in view.edges().of(vertex) {
                let next_distance = dist + cost(&edge);
                if next_distance > self.max_distance {
                    continue;
                }
                if next_distance < buffers.distance_of(edge.to) {
                    buffers.reach::<TRACK_REACHED>(edge.to, next_distance, Some(source));
                }
            }
        }

        Ok(())
    }

    fn run_each<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>, const TRACK_REACHED: bool>(
        &self,
        buffers: &mut SearchBuffers<S::Id>,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
        cost: impl Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>, VertexId<S::Id>) -> f64,
        mut on_reach: impl FnMut(VertexId<S::Id>, DijkstraReached<S::Id>),
    ) -> VisitResult<()> {
        buffers.prepare(view.id_bound());
        for source in sources {
            if view.vertex(source).is_none() {
                return Err(VisitError::VertexNotFound);
            }
            if !buffers.distance_of(source).is_finite() {
                buffers.reach::<TRACK_REACHED>(source, 0.0, Some(source), 0.0);
            }
        }

        while let Some(entry) = buffers.heap.pop() {
            let distance = entry.priority();
            let vertex = entry.vertex;
            if distance > buffers.distance_of(vertex) {
                continue; // stale entry, superseded by a shorter path found since
            }
            let source = buffers
                .previous_of(vertex)
                .expect("reached vertices always have a source");
            on_reach(vertex, DijkstraReached { distance, source });

            for edge in view.edges().of(vertex) {
                let next_distance = distance + cost(&edge, source);
                if next_distance > self.max_distance {
                    continue;
                }
                if next_distance < buffers.distance_of(edge.to) {
                    buffers.reach::<TRACK_REACHED>(
                        edge.to,
                        next_distance,
                        Some(source),
                        next_distance,
                    );
                }
            }
        }

        Ok(())
    }
}
