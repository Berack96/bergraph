//! Directed cycle detection, bound to directed graphs: three-color DFS via
//! [`GraphEdgeStorageDirected::children_of`].

use crate::{
    edges::GraphEdgeStorageDirected, graph::GraphView, vertices::VertexId, visits::VertexMarks,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Color {
    White,
    Gray,
    Black,
}

/// Finds a cycle in the view, following edge direction. `None` if the graph is a DAG.
#[derive(Debug, Clone, Copy)]
pub struct CycleDetection;

impl CycleDetection {
    /// Runs the visit over the whole `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorageDirected, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> Option<Vec<VertexId<S::Id>>> {
        let mut colors: VertexMarks<Color> = VertexMarks::with_len(view.id_bound(), Color::White);
        let mut path: Vec<VertexId<S::Id>> = Vec::new();
        let mut neighbor_buf: Vec<VertexId<S::Id>> = Vec::new();
        let mut stack = Vec::new();

        for start in view.ids() {
            if *colors.get(start) != Color::White {
                continue;
            }

            colors.set(start, Color::Gray);
            path.push(start);
            let n_start = neighbor_buf.len();
            neighbor_buf.extend(view.edges().children_of(start).map(|e| e.to));
            let n_end = neighbor_buf.len();
            stack.push((n_start, n_end, n_start));

            while let Some((n_start, n_end, mut index)) = stack.pop() {
                if index >= n_end {
                    neighbor_buf.truncate(n_start);
                    let finished = path.pop().expect("a pushed vertex is always on the path");
                    colors.set(finished, Color::Black);
                    continue;
                }

                let next = neighbor_buf[index];
                index += 1;
                stack.push((n_start, n_end, index));

                match *colors.get(next) {
                    Color::White => {
                        colors.set(next, Color::Gray);
                        path.push(next);
                        let next_start = neighbor_buf.len();
                        neighbor_buf.extend(view.edges().children_of(next).map(|e| e.to));
                        let next_end = neighbor_buf.len();
                        stack.push((next_start, next_end, next_start));
                    }
                    Color::Gray => {
                        let cycle_start = path
                            .iter()
                            .position(|&v| v == next)
                            .expect("a gray vertex is always on the current path");
                        return Some(path[cycle_start..].to_vec());
                    }
                    Color::Black => {}
                }
            }
        }

        None
    }
}
