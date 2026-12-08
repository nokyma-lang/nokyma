use std::sync::mpsc;
use std::thread;

pub fn run_even_double_pipeline(inputs: &[i64], queue_cap: usize) -> i64 {
    let cap = queue_cap.max(1);
    let (tx1, rx1) = mpsc::sync_channel::<i64>(cap);
    let (tx2, rx2) = mpsc::sync_channel::<i64>(cap);
    let (tx3, rx3) = mpsc::sync_channel::<i64>(cap);

    let data = inputs.to_vec();
    let h_feed = thread::spawn(move || {
        for x in data {
            tx1.send(x).unwrap();
        }
    });
    let h_filt = thread::spawn(move || {
        for x in rx1 {
            if x % 2 == 0 {
                tx2.send(x).unwrap();
            }
        }
    });
    let h_dbl = thread::spawn(move || {
        for x in rx2 {
            tx3.send(x * 2).unwrap();
        }
    });

    let total: i64 = rx3.iter().sum();
    h_feed.join().unwrap();
    h_filt.join().unwrap();
    h_dbl.join().unwrap();
    total
}
