use std::collections::HashMap;

fn main() {
    let mut m: HashMap<String, i64> = HashMap::new();
    for i in 0..100_000i64 {
        m.insert(format!("k_{}", i), i);
    }
    let mut sum: i64 = 0;
    for j in 0..100_000i64 {
        sum += *m.get(&format!("k_{}", j)).unwrap_or(&0);
    }
    println!("{}", sum);
}
