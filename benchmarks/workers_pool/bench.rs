use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;

fn main() {
    let n: i64 = 20_000;
    let (jtx, jrx) = mpsc::sync_channel::<Option<i64>>(256);
    let (otx, orx) = mpsc::sync_channel::<i64>(256);
    let jrx = Arc::new(Mutex::new(jrx));
    let mut handles = Vec::new();
    for _ in 0..4 {
        let rx = Arc::clone(&jrx);
        let tx = otx.clone();
        handles.push(thread::spawn(move || loop {
            let msg = rx.lock().unwrap().recv().unwrap();
            match msg {
                Some(x) => tx.send(x * 2 + 1).unwrap(),
                None => break,
            }
        }));
    }
    let prod = thread::spawn(move || {
        for i in 0..n {
            jtx.send(Some(i)).unwrap();
        }
        for _ in 0..4 {
            jtx.send(None).unwrap();
        }
    });
    let mut sum: i64 = 0;
    for _ in 0..n {
        sum += orx.recv().unwrap();
    }
    prod.join().unwrap();
    for h in handles {
        h.join().unwrap();
    }
    println!("{}", sum);
}
