use std::sync::{mpsc, Arc, Mutex};
use std::thread;

pub fn parallel_square_sum(inputs: &[i64], workers: usize, queue_cap: usize) -> i64 {
    if inputs.is_empty() {
        return 0;
    }
    let w_cnt = workers.max(1);
    let cap = queue_cap.max(1);
    let (job_tx, job_rx) = mpsc::sync_channel::<i64>(cap);
    let (res_tx, res_rx) = mpsc::sync_channel::<i64>(cap);
    let shared_rx = Arc::new(Mutex::new(job_rx));

    let mut handles = Vec::with_capacity(w_cnt + 1);
    for _ in 0..w_cnt {
        let rx = Arc::clone(&shared_rx);
        let tx = res_tx.clone();
        handles.push(thread::spawn(move || loop {
            let item = { rx.lock().unwrap().recv() };
            match item {
                Ok(v) => {
                    tx.send(v * v).unwrap();
                }
                Err(_) => break,
            }
        }));
    }
    drop(res_tx);

    let data = inputs.to_vec();
    handles.push(thread::spawn(move || {
        for v in data {
            job_tx.send(v).unwrap();
        }
    }));

    let mut total = 0_i64;
    for _ in 0..inputs.len() {
        total += res_rx.recv().unwrap();
    }
    for h in handles {
        h.join().unwrap();
    }
    total
}
