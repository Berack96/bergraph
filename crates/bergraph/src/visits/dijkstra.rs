//! Dijkstra shortest-path visit, available for any graph, directed or undirected.

use crate::{
    edges::{EdgeView, GraphEdgeStorage, GraphEdgeStorageDirected},
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::{RadixHeap, SearchBuffers, VisitError, VisitResult, reconstruct_path_slice},
};

/// Reusable buffers for [`Dijkstra::visit_bidirectional_with`], holding both the forward and
/// backward search frontiers.
#[derive(Debug)]
pub struct BidirectionalSearchBuffers<I: UnsignedId> {
    forward: SearchBuffers<I>,
    backward: SearchBuffers<I>,
}

impl<I: UnsignedId> Default for BidirectionalSearchBuffers<I> {
    fn default() -> Self {
        Self {
            forward: SearchBuffers::default(),
            backward: SearchBuffers::default(),
        }
    }
}

/// Shortest paths from a start vertex to every vertex it reaches, from [`Dijkstra::visit_all`].
#[derive(Debug)]
pub struct ShortestPathTree<I: UnsignedId> {
    distance: Vec<f64>,
    previous: Vec<Option<VertexId<I>>>,
}

impl<I: UnsignedId> ShortestPathTree<I> {
    /// Total weight of the shortest path to `vertex`, `None` if the start does not reach it.
    pub fn distance(&self, vertex: VertexId<I>) -> Option<f64> {
        self.distance
            .get(vertex.id())
            .copied()
            .filter(|d| d.is_finite())
    }

    /// Vertex sequence of the shortest path from the start to `vertex`, `None` if unreached.
    pub fn path_to(&self, vertex: VertexId<I>) -> Option<Vec<VertexId<I>>> {
        self.distance(vertex)
            .map(|_| reconstruct_path_slice(vertex, &self.previous))
    }
}

/// Shortest path from a start vertex to `target`: the vertex sequence and its total weight; see
/// [`visit_all`](Self::visit_all) for the paths to every vertex.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dijkstra<I: UnsignedId> {
    target: VertexId<I>,
}

impl<I: UnsignedId> Dijkstra<I> {
    /// Search for the shortest path to `target`.
    pub fn new(target: VertexId<I>) -> Self {
        Self { target }
    }

    /// Runs the visit from `start`, `cost` giving the non-negative weight of each edge.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` or the target is not in `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage<Id = I>, G: GraphView<V, S>>(
        &self,
        view: &G,
        start: VertexId<I>,
        cost: impl Fn(&EdgeView<'_, S::Edge, I, S::EdgeKey>) -> f64,
    ) -> VisitResult<Option<(Vec<VertexId<I>>, f64)>> {
        if view.vertex(start).is_none() || view.vertex(self.target).is_none() {
            return Err(VisitError::VertexNotFound);
        }
        let mut buffers = SearchBuffers::default();
        search::<_, _, _, _, false>(&mut buffers, view, start, Some(self.target), cost);

        let total = buffers.distance_of(self.target);
        if !total.is_finite() {
            return Ok(None);
        }
        Ok(Some((
            reconstruct_path_slice(self.target, &buffers.previous),
            total,
        )))
    }

    /// Same as [`visit`](Self::visit), reusing `buffers` instead of allocating new ones.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` or the target is not in `view`.
    pub fn visit_with<V: 'static, S: GraphEdgeStorage<Id = I>, G: GraphView<V, S>>(
        &self,
        buffers: &mut SearchBuffers<I>,
        view: &G,
        start: VertexId<I>,
        cost: impl Fn(&EdgeView<'_, S::Edge, I, S::EdgeKey>) -> f64,
    ) -> VisitResult<Option<(Vec<VertexId<I>>, f64)>> {
        if view.vertex(start).is_none() || view.vertex(self.target).is_none() {
            return Err(VisitError::VertexNotFound);
        }

        search::<_, _, _, _, true>(buffers, view, start, Some(self.target), cost);

        let total = buffers.distance_of(self.target);
        if !total.is_finite() {
            return Ok(None);
        }
        Ok(Some((
            reconstruct_path_slice(self.target, &buffers.previous),
            total,
        )))
    }

    /// Shortest paths from `start` to every vertex it reaches, `cost` giving the non-negative
    /// weight of each edge; for distances only, see [`MultiSourceDijkstra`](super::MultiSourceDijkstra).
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` is not in `view`.
    pub fn visit_all<V: 'static, S: GraphEdgeStorage<Id = I>, G: GraphView<V, S>>(
        view: &G,
        start: VertexId<I>,
        cost: impl Fn(&EdgeView<'_, S::Edge, I, S::EdgeKey>) -> f64,
    ) -> VisitResult<ShortestPathTree<I>> {
        if view.vertex(start).is_none() {
            return Err(VisitError::VertexNotFound);
        }
        let mut buffers = SearchBuffers::default();
        search::<_, _, _, _, false>(&mut buffers, view, start, None, cost);
        Ok(ShortestPathTree {
            distance: buffers.distance,
            previous: buffers.previous,
        })
    }

    /// Point-to-point bidirectional Dijkstra, expanding simultaneously from `start` (via
    /// `children_of`) and `target` (via `parents_of`).
    ///
    /// Opt-in optimization for storages with fast `parents_of` (such as [`AdjCsr`](crate::graph_edges::AdjCsr)
    /// built with a reverse index or undirected, or [`AdjMatrix`](crate::graph_edges::AdjMatrix)):
    /// typically explores far fewer vertices than unidirectional [`visit`](Self::visit). Avoid on
    /// [`AdjList`](crate::graph_edges::AdjList) or forward-only CSRs where `parents_of` scans all
    /// edges. Tie-breaking among equal-weight shortest paths may differ from [`visit`](Self::visit).
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` or the target is not in `view`.
    pub fn visit_bidirectional<
        V: 'static,
        S: GraphEdgeStorageDirected<Id = I>,
        G: GraphView<V, S>,
    >(
        &self,
        view: &G,
        start: VertexId<I>,
        cost: impl Fn(&EdgeView<'_, S::Edge, I, S::EdgeKey>) -> f64,
    ) -> VisitResult<Option<(Vec<VertexId<I>>, f64)>> {
        self.run_bidirectional::<_, _, _, false>(
            &mut BidirectionalSearchBuffers::default(),
            view,
            start,
            cost,
        )
    }

    /// Same as [`visit_bidirectional`](Self::visit_bidirectional), reusing `buffers` across calls.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` or the target is not in `view`.
    pub fn visit_bidirectional_with<
        V: 'static,
        S: GraphEdgeStorageDirected<Id = I>,
        G: GraphView<V, S>,
    >(
        &self,
        buffers: &mut BidirectionalSearchBuffers<I>,
        view: &G,
        start: VertexId<I>,
        cost: impl Fn(&EdgeView<'_, S::Edge, I, S::EdgeKey>) -> f64,
    ) -> VisitResult<Option<(Vec<VertexId<I>>, f64)>> {
        self.run_bidirectional::<_, _, _, true>(buffers, view, start, cost)
    }

    fn run_bidirectional<
        V: 'static,
        S: GraphEdgeStorageDirected<Id = I>,
        G: GraphView<V, S>,
        const TRACK_REACHED: bool,
    >(
        &self,
        buffers: &mut BidirectionalSearchBuffers<I>,
        view: &G,
        start: VertexId<I>,
        cost: impl Fn(&EdgeView<'_, S::Edge, I, S::EdgeKey>) -> f64,
    ) -> VisitResult<Option<(Vec<VertexId<I>>, f64)>> {
        if view.vertex(start).is_none() || view.vertex(self.target).is_none() {
            return Err(VisitError::VertexNotFound);
        }
        if start == self.target {
            return Ok(Some((vec![start], 0.0)));
        }

        let bound = view.id_bound();
        buffers.forward.prepare(bound);
        buffers.backward.prepare(bound);
        buffers
            .forward
            .reach::<TRACK_REACHED>(start, 0.0, None, 0.0);
        buffers
            .backward
            .reach::<TRACK_REACHED>(self.target, 0.0, None, 0.0);

        let mut best_dist = f64::INFINITY;
        let mut meeting: Option<VertexId<I>> = None;

        while let (Some(&fwd_top), Some(&bwd_top)) =
            (buffers.forward.heap.peek(), buffers.backward.heap.peek())
        {
            if fwd_top.priority() + bwd_top.priority() >= best_dist {
                break;
            }
            if fwd_top.key <= bwd_top.key {
                let entry = buffers.forward.heap.pop().expect("peeked Some");
                let distance = entry.priority();
                let vertex = entry.vertex;
                if distance > buffers.forward.distance_of(vertex) {
                    continue;
                }
                for edge in view.edges().children_of(vertex) {
                    let next_dist = distance + cost(&edge);
                    if next_dist < buffers.forward.distance_of(edge.to) {
                        buffers.forward.reach::<TRACK_REACHED>(
                            edge.to,
                            next_dist,
                            Some(vertex),
                            next_dist,
                        );
                        let other = buffers.backward.distance_of(edge.to);
                        if other.is_finite() {
                            let total = next_dist + other;
                            if total < best_dist {
                                best_dist = total;
                                meeting = Some(edge.to);
                            }
                        }
                    }
                }
            } else {
                let entry = buffers.backward.heap.pop().expect("peeked Some");
                let distance = entry.priority();
                let vertex = entry.vertex;
                if distance > buffers.backward.distance_of(vertex) {
                    continue;
                }
                for edge in view.edges().parents_of(vertex) {
                    let next_dist = distance + cost(&edge);
                    if next_dist < buffers.backward.distance_of(edge.from) {
                        buffers.backward.reach::<TRACK_REACHED>(
                            edge.from,
                            next_dist,
                            Some(vertex),
                            next_dist,
                        );
                        let other = buffers.forward.distance_of(edge.from);
                        if other.is_finite() {
                            let total = next_dist + other;
                            if total < best_dist {
                                best_dist = total;
                                meeting = Some(edge.from);
                            }
                        }
                    }
                }
            }
        }

        let Some(mid) = meeting else {
            return Ok(None);
        };
        let mut path = reconstruct_path_slice(mid, &buffers.forward.previous);
        let mut cur = mid;
        while let Some(next) = buffers.backward.previous_of(cur) {
            path.push(next);
            cur = next;
        }
        Ok(Some((path, best_dist)))
    }

    /// Shortest-path tree from `start` using a monotone 65-bucket radix heap instead of a 4-ary
    /// comparison heap.
    ///
    /// Opt-in optimization for large graphs with non-negative `f64` edge weights where
    /// deterministic tie-breaking by vertex id among equal-distance vertices is not required:
    /// `push` is O(1) without heap sifting.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` is not in `view`.
    pub fn visit_all_radix<V: 'static, S: GraphEdgeStorage<Id = I>, G: GraphView<V, S>>(
        view: &G,
        start: VertexId<I>,
        cost: impl Fn(&EdgeView<'_, S::Edge, I, S::EdgeKey>) -> f64,
    ) -> VisitResult<ShortestPathTree<I>> {
        if view.vertex(start).is_none() {
            return Err(VisitError::VertexNotFound);
        }
        let bound = view.id_bound();
        let mut distance = vec![f64::INFINITY; bound];
        let mut previous = vec![None; bound];
        let mut heap = RadixHeap::new();

        distance[start.id()] = 0.0;
        heap.push(0.0, start);

        while let Some((dist, vertex)) = heap.pop() {
            if dist > distance[vertex.id()] {
                continue;
            }
            for edge in view.edges().of(vertex) {
                let next_distance = dist + cost(&edge);
                let to = edge.to.id();
                if to >= distance.len() {
                    distance.resize(to + 1, f64::INFINITY);
                    previous.resize(to + 1, None);
                }
                if next_distance < distance[to] {
                    distance[to] = next_distance;
                    previous[to] = Some(vertex);
                    heap.push(next_distance, edge.to);
                }
            }
        }

        Ok(ShortestPathTree { distance, previous })
    }
}

/// Settles vertices from `start` in distance order into `buffers`, until `target` if given.
fn search<
    I: UnsignedId,
    V: 'static,
    S: GraphEdgeStorage<Id = I>,
    G: GraphView<V, S>,
    const TRACK_REACHED: bool,
>(
    buffers: &mut SearchBuffers<I>,
    view: &G,
    start: VertexId<I>,
    target: Option<VertexId<I>>,
    cost: impl Fn(&EdgeView<'_, S::Edge, I, S::EdgeKey>) -> f64,
) {
    buffers.prepare(view.id_bound());
    buffers.reach::<TRACK_REACHED>(start, 0.0, None, 0.0);

    while let Some(entry) = buffers.heap.pop() {
        let distance = entry.priority();
        let vertex = entry.vertex;
        if Some(vertex) == target {
            break;
        }
        if distance > buffers.distance_of(vertex) {
            continue;
        }

        for edge in view.edges().of(vertex) {
            let next_distance = distance + cost(&edge);
            if next_distance < buffers.distance_of(edge.to) {
                buffers.reach::<TRACK_REACHED>(edge.to, next_distance, Some(vertex), next_distance);
            }
        }
    }
}
