// 負の添字は usize への変換で範囲外となる。論理長の上限は 4096 である。
fn element(values: &[i32], index: i32) -> i32 {
    values.get(index as usize).copied().unwrap_or(-1)
}

fn sum(values: &[i32]) -> i32 {
    let mut total = 0;
    let mut i = 0;
    while i < values.len() as i32 {
        total += element(values, i);
        i += 1;
    }
    total
}

#[unsafe(no_mangle)]
pub extern "C" fn run(mode: i32, length: i32, index: i32) -> i32 {
    if !(0..=1).contains(&mode) || !(0..=4096).contains(&length) {
        return -2;
    }
    let mut values = Vec::new();
    if values.try_reserve_exact(length as usize + 1).is_err() {
        return -3;
    }
    for i in 0..length {
        values.push(i * 17 + 3);
    }
    if mode == 0 { sum(&values) } else { element(&values, index) }
}
