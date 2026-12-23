fn count(l: Layout) -> Definition {
    let mut b = Builder::new(8, 2);
    let w = wires(0, 8);
    b.right.push(port(shape::POPULATION, &[&w[..6]]));
    b.right.push(port(DEGREE, &[&w[..2], &w[6..]]));
    let next = b.increment(&w[1]);
    b.unsigned(&w[2], MAX_Y + 1);
    let width = degree_bits(l);
    assert!(MAX_Y + l.slots < width);
    let mut totals = w[6..].to_vec();
    for (side, total) in totals.iter_mut().enumerate() {
        for (i, bit) in b.bits(&w[4 + side], l.slots + 1).into_iter().enumerate() {
            let part = b.mul(bit, Expr::word(&w[2]).scale(E::new(1 << i, 0)));
            let part = b.base(part);
            *total = b.add_width(total, &part, width);
        }
    }
    b.left.push(port(DEGREE, &[&[w[0].clone(), next], &totals]));
    b.finish(None, totals)
}
