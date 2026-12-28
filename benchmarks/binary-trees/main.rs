struct Node {
    left: Option<Box<Node>>,
    right: Option<Box<Node>>,
}

fn build(depth: i32) -> Box<Node> {
    let mut root = Box::new(Node {
        left: None,
        right: None,
    });
    if depth > 0 {
        root.left = Some(build(depth - 1));
        root.right = Some(build(depth - 1));
    }
    root
}

fn walk(mut root: Box<Node>) -> i32 {
    let right = root.right.take().map_or(0, walk);
    let left = root.left.take().map_or(0, walk);
    right.wrapping_add(left).wrapping_add(1)
}

#[inline(never)]
fn benchmark(n: i32) -> i32 {
    let maximum = n.max(6);
    let mut result = 0_i32;
    result = result.wrapping_mul(31).wrapping_add(walk(build(maximum + 1)));
    let long_lived = build(maximum);
    for depth in (4..=maximum).step_by(2) {
        let mut remaining = 1_u32 << (maximum - depth + 4);
        let mut check = 0_i32;
        while remaining > 0 {
            check = check.wrapping_add(walk(build(depth)));
            remaining -= 1;
        }
        result = result.wrapping_mul(31).wrapping_add(check);
    }
    result.wrapping_mul(31).wrapping_add(walk(long_lived))
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
#[no_mangle]
pub extern "C" fn run() -> i32 {
    benchmark(10)
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
fn main() {
    let n = 10;
    println!("{}", benchmark(std::hint::black_box(n)));
}
