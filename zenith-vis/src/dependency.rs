use super::*;
use std::{collections::VecDeque, f64::consts::TAU};

fn check(count: usize, edges: &[(usize, usize)]) -> Result<()> {
    ensure!(count > 0, "expected at least one node");
    for &(from, to) in edges {
        ensure!(
            from < count && to < count,
            "edge {from} -> {to} outside 0..{count}"
        );
    }
    Ok(())
}

fn ranks(count: usize, edges: &[(usize, usize)]) -> Result<Vec<usize>> {
    check(count, edges)?;
    let mut incoming = vec![0; count];
    let mut children = vec![Vec::new(); count];
    for &(from, to) in edges {
        incoming[to] += 1;
        children[from].push(to);
    }
    let mut queue: VecDeque<_> = (0..count).filter(|&i| incoming[i] == 0).collect();
    let mut rank = vec![0; count];
    while let Some(node) = queue.pop_front() {
        for &next in &children[node] {
            rank[next] = rank[next].max(rank[node] + 1);
            incoming[next] -= 1;
            if incoming[next] == 0 {
                queue.push_back(next);
            }
        }
    }
    ensure!(
        incoming.iter().all(|&n| n == 0),
        "cycle in DAG, use node_graph for cyclic input"
    );
    Ok(rank)
}

const HALF_WIDTH: f64 = 37.;
const HALF_HEIGHT: f64 = 13.;

fn boundary([x, y]: Point, [u, v]: Point) -> Point {
    let k = ((u - x).abs() / HALF_WIDTH).max((v - y).abs() / HALF_HEIGHT);
    [x + (u - x) / k, y + (v - y) / k]
}

pub(super) fn draw(
    title: &str,
    labels: &[&str],
    edges: &[(usize, usize)],
    centers: &[Point],
    size: Point,
    levels: Option<&[usize]>,
) -> View {
    let mut c = Canvas::default();
    for &(from, to) in edges {
        let [a, b] = [centers[from], centers[to]];
        if from == to {
            let [x, y] = a;
            c.path(
                vec![[x - 12., y - 13.], [x - 12., y - 29.], [x + 12., y - 29.]],
                1.6,
                MUTED,
            );
            c.arrow([x + 12., y - 29.], [x + 12., y - 13.], 1.6, MUTED);
        } else if let Some(rank) = levels
            && rank[to] > rank[from] + 1
        {
            let side = if a[0] + b[0] < size[0] { -1. } else { 1. };
            let gutter = if side < 0. { 9. } else { size[0] - 9. };
            let start = a[0] + side * 24.;
            let end = b[0] + side * 24.;
            let first = a[1] + 25.;
            let last = b[1] - 25.;
            c.path(
                vec![
                    [start, a[1] + HALF_HEIGHT],
                    [start, first],
                    [gutter, first],
                    [gutter, last],
                    [end, last],
                ],
                1.7,
                MUTED,
            );
            c.arrow([end, last], [end, b[1] - HALF_HEIGHT], 1.7, MUTED);
        } else {
            c.arrow(boundary(a, b), boundary(b, a), 1.7, MUTED);
        }
    }
    for (i, &[x, y]) in centers.iter().enumerate() {
        let tint = COLORS[i % COLORS.len()];
        c.rect(
            [x - HALF_WIDTH, y - HALF_HEIGHT],
            [x + HALF_WIDTH, y + HALF_HEIGHT],
            mix(RULE, tint, 0.12),
        );
        c.rect(
            [x - HALF_WIDTH, y - HALF_HEIGHT],
            [x - HALF_WIDTH + 3., y + HALF_HEIGHT],
            tint,
        );
        c.text([x + 1., y], fit(labels[i], 10), 11., INK, Align::Center);
    }
    let mut view = View::drawing(
        title,
        format!("{} nodes · {} edges", labels.len(), edges.len()),
        c,
    );
    view.size = size;
    view
}

pub fn dag(labels: &[&str], edges: &[(usize, usize)]) -> Result<View> {
    let rank = ranks(labels.len(), edges)?;
    let depth = *rank.iter().max().unwrap();
    let mut counts = vec![0; depth + 1];
    for &level in &rank {
        counts[level] += 1;
    }
    let width = W.max(*counts.iter().max().unwrap() as f64 * 86. + 28.);
    let height = H.max(depth as f64 * 50. + 98.);
    let mut offset = vec![0; depth + 1];
    let centers: Vec<_> = rank
        .iter()
        .map(|&level| {
            let x = 14. + (offset[level] as f64 + 0.5) * (width - 28.) / counts[level] as f64;
            offset[level] += 1;
            let fraction = if depth == 0 {
                0.5
            } else {
                level as f64 / depth as f64
            };
            [x, 64. + fraction * (height - 98.)]
        })
        .collect();
    Ok(draw(
        "DAG",
        labels,
        edges,
        &centers,
        [width, height],
        Some(&rank),
    ))
}

pub fn node_graph(labels: &[&str], edges: &[(usize, usize)]) -> Result<View> {
    check(labels.len(), edges)?;
    let n = labels.len();
    let radius = n as f64 * 89. / TAU;
    let size = [W.max(2. * radius + 110.), H.max(2. * radius + 106.)];
    let centers: Vec<_> = (0..n)
        .map(|i| {
            let theta = TAU * i as f64 / n as f64;
            if n == 1 {
                return [W / 2., H / 2. + 20.];
            }
            [
                size[0] / 2. + (size[0] / 2. - 55.) * theta.sin(),
                size[1] / 2. + 20. - (size[1] / 2. - 53.) * theta.cos(),
            ]
        })
        .collect();
    Ok(draw("Node graph", labels, edges, &centers, size, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dag_orders_every_predecessor_and_keeps_disconnected_nodes() -> Result<()> {
        let edges = [(3, 0), (0, 1), (3, 1), (2, 1)];
        assert_eq!(ranks(5, &edges)?, [1, 2, 0, 0, 0]);
        let labels = ["A", "B", "C"];
        let cyclic = [(0, 1), (1, 2), (2, 0), (0, 0)];
        assert!(dag(&labels, &cyclic[..3]).is_err());
        assert!(dag(&labels, &cyclic[3..]).is_err());
        assert_eq!(
            node_graph(&labels, &cyclic)?
                .to_svg()
                .matches("<polygon")
                .count(),
            4
        );
        for f in [dag, node_graph] {
            assert!(f(&labels, &[(0, 3)]).is_err());
            assert!(f(&[], &[]).is_err());
        }
        Ok(())
    }
}
