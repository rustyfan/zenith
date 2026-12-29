use super::*;

pub enum Node<'a> {
    Leaf(&'a str, f64),
    Branch(&'a str, Vec<Node<'a>>),
}

struct Item<'a> {
    name: &'a str,
    weight: f64,
    children: Vec<usize>,
    depth: usize,
    center: f64,
}

fn collect<'a>(
    node: &Node<'a>,
    depth: usize,
    items: &mut Vec<Item<'a>>,
    leaves: &mut usize,
) -> Result<usize> {
    let start = *leaves;
    let (name, weight, children) = match node {
        Node::Leaf(name, weight) => {
            *leaves += 1;
            (*name, *weight, Vec::new())
        }
        Node::Branch(name, nodes) => {
            ensure!(!nodes.is_empty(), "empty branch {name}");
            let mut children = Vec::new();
            let mut total = 0.;
            for child in nodes {
                let id = collect(child, depth + 1, items, leaves)?;
                total += items[id].weight;
                children.push(id);
            }
            (*name, total, children)
        }
    };
    ensure!(
        weight > 0. && weight.is_finite(),
        "expected a positive finite weight for {name}"
    );
    items.push(Item {
        name,
        weight,
        children,
        depth,
        center: (start + *leaves) as f64 / 2.,
    });
    Ok(items.len() - 1)
}

pub fn tree(root: &Node<'_>) -> Result<View> {
    let mut items = Vec::new();
    let mut leaves = 0;
    collect(root, 0, &mut items, &mut leaves)?;
    let depth = items.iter().map(|n| n.depth).max().unwrap();
    let width = W.max(leaves as f64 * 86. + 28.);
    let height = H.max(depth as f64 * 50. + 98.);
    let mut edges = Vec::new();
    let mut centers = Vec::new();
    let mut labels = Vec::new();
    for (id, item) in items.iter().enumerate() {
        let fraction = if depth == 0 {
            0.5
        } else {
            item.depth as f64 / depth as f64
        };
        centers.push([
            14. + item.center * (width - 28.) / leaves as f64,
            64. + fraction * (height - 98.),
        ]);
        labels.push(item.name);
        edges.extend(item.children.iter().map(|&child| (id, child)));
    }
    Ok(dependency::draw(
        "Tree",
        &labels,
        &edges,
        &centers,
        [width, height],
        None,
    ))
}

fn tiles(c: &mut Canvas, items: &[Item<'_>], id: usize, [x, y]: Point, [w, h]: Point) {
    let item = &items[id];
    let leaf = item.children.is_empty();
    let color = COLORS[id % COLORS.len()];
    let fill = if leaf { mix(PANEL, color, 0.45) } else { RULE };
    c.rect([x, y], [x + w, y + h], fill);
    let header = if w >= 35. && h >= 32. { 21. } else { 0. };
    if header > 0. {
        c.text(
            [x + 6., y + 10.5],
            fit(item.name, ((w - 12.) / 7.) as usize),
            11.,
            INK,
            Align::Left,
        );
    }
    if leaf {
        let text = number(item.weight);
        if h > 48. && w > 12. + 8. * text.len() as f64 {
            c.text([x + 6., y + h - 14.], text, 14., INK, Align::Left);
        }
        return;
    }
    if w < 6. || h < 6. + header {
        return;
    }
    let origin = [x + 2., y + header + 2.];
    let available = [w - 4., h - header - 4.];
    let axis = usize::from(available[1] > available[0]);
    let mut offset = 0.;
    for &child in &item.children {
        let mut size = available;
        size[axis] *= items[child].weight / item.weight;
        let mut at = origin;
        at[axis] += offset;
        tiles(c, items, child, at, size);
        offset += size[axis];
    }
}

pub fn treemap(root: &Node<'_>) -> Result<View> {
    let mut items = Vec::new();
    let root = collect(root, 0, &mut items, &mut 0)?;
    let mut c = Canvas::default();
    tiles(&mut c, &items, root, [18., 45.], [W - 36., H - 63.]);
    Ok(View::drawing(
        "Treemap",
        format!("total  {}", number(items[root].weight)),
        c,
    ))
}
