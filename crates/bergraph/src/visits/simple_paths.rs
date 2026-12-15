//! All simple paths visit, bound to directed graphs: enumerates every simple path (no
//! repeated vertex) from a start vertex to `target`, via
//! [`GraphEdgeStorageDirected::children_of`]; exponential in the worst case, since a dense or
//! highly connected graph can have exponentially many simple paths between two vertices, so
//! it's fine for small or sparse graphs but not meant for large dense ones.

use crate::{
    edges::GraphEdgeStorageDirected,
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::{VertexMarks, VisitError, VisitResult},
};

/// Every simple path (no repeated vertex) from a start vertex to `target`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllSimplePaths<I: UnsignedId> {
    target: VertexId<I>,
}

impl<I: UnsignedId> AllSimplePaths<I> {
    /// Search for every simple path to `target`.
    pub fn new(target: VertexId<I>) -> Self {
        Self { target }
    }

    /// Runs the visit from `start`.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` or the target is not in `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorageDirected<Id = I>, G: GraphView<V, S>>(
        &self,
        view: &G,
        start: VertexId<I>,
    ) -> VisitResult<Vec<Vec<VertexId<I>>>> {
        if view.vertex(start).is_none() || view.vertex(self.target).is_none() {
            return Err(VisitError::VertexNotFound);
        }

        let mut paths = Vec::new();
        if start == self.target {
            paths.push(vec![start]);
        }

        let mut on_path: VertexMarks<bool> = VertexMarks::with_len(view.id_bound(), false);
        let mut path = vec![start];
        on_path.set(start, true);

        let mut neighbor_buf: Vec<VertexId<S::Id>> =
            view.edges().children_of(start).map(|e| e.to).collect();
        let mut stack = vec![(0usize, neighbor_buf.len(), 0usize)];

        while let Some((n_start, n_end, mut index)) = stack.pop() {
            if index >= n_end {
                neighbor_buf.truncate(n_start);
                let finished = path.pop().expect("a pushed vertex is always on the path");
                on_path.set(finished, false);
                continue;
            }

            let next = neighbor_buf[index];
            index += 1;
            stack.push((n_start, n_end, index));

            if *on_path.get(next) {
                continue;
            }
            if next == self.target {
                let mut found = path.clone();
                found.push(next);
                paths.push(found);
                continue;
            }

            path.push(next);
            on_path.set(next, true);
            let next_start = neighbor_buf.len();
            neighbor_buf.extend(view.edges().children_of(next).map(|e| e.to));
            let next_end = neighbor_buf.len();
            stack.push((next_start, next_end, next_start));
        }

        Ok(paths)
    }
}
