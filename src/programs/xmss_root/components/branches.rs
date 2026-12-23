// A strictly increasing rank excludes disconnected authentication paths.
fn ranks(
    b: &mut Builder,
    stamp: &crate::description::WordSource,
) -> [crate::description::WordSource; 2] {
    let rank = b.slice(stamp, 0, 63);
    let next = b.shifted(&rank, 1, 1);
    [rank, next]
}

fn branch(children: usize) -> Definition {
    let mut b = Builder::new(10, 4);
    let w = wires(0, 10);
    let prefix = [
        b.slice(&w[0], 0, CHILD_BITS as usize),
        b.slice(&w[0], CHILD_BITS as usize, LEVEL_BITS as usize),
    ];
    let parent = b.slice(&w[0], POSITION_SHIFT as usize, 64 - POSITION_SHIFT as usize);
    let [rank, next] = ranks(&mut b, &w[1]);
    let hash = b.hash(&w[2..]);
    b.right
        .push(port(AUTH, &[&prefix, &[parent.clone(), rank], &hash]));
    for (j, digest) in w[2..].chunks_exact(4).enumerate() {
        if children & (1 << j) != 0 {
            let pos = b.shifted(&parent, 1, j as u64);
            b.left
                .push(port(AUTH, &[&prefix, &[pos, next.clone()], digest]));
        }
    }
    b.finish(None, hash)
}

fn fork() -> Definition {
    let mut b = Builder::new(8, 0);
    let w = wires(0, 8);
    let [rank, next] = ranks(&mut b, &w[3]);
    b.right.push(port(AUTH, &[&w[..3], &[rank], &w[4..]]));
    let child = port(AUTH, &[&w[..3], &[next], &w[4..]]);
    b.left.extend([child.clone(), child]);
    b.finish(None, vec![])
}
