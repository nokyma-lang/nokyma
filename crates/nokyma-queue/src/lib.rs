//! # `nokyma-queue` — Cola Multi-Agente con `unique QueueMsg` y Dead-Letter Queue
//!
//! Si un agente consumidor aborta o retorna sin invocar `ack()`, el `Drop` de [`QueueMsgInner`]
//! reencola automáticamente el mensaje o lo deriva a la `dlq` al alcanzar `max_attempts`.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct QueuedItem {
    pub body: String,
    pub attempts: u32,
}

pub struct QueueState {
    pub ready: VecDeque<QueuedItem>,
    pub dlq: Vec<QueuedItem>,
    pub max_attempts: u32,
    pub acked: usize,
    pub requeued: usize,
}

#[derive(Clone)]
pub struct QueueCapHandle(pub Arc<Mutex<QueueState>>);

impl QueueCapHandle {
    pub fn open(max_attempts: u32) -> Self {
        Self(Arc::new(Mutex::new(QueueState {
            ready: VecDeque::new(),
            dlq: Vec::new(),
            max_attempts,
            acked: 0,
            requeued: 0,
        })))
    }

    pub fn push(&self, body: String) {
        let mut guard = self.0.lock().unwrap();
        guard.ready.push_back(QueuedItem { body, attempts: 0 });
    }

    pub fn lease(&self) -> Option<QueueMsgHandle> {
        let mut guard = self.0.lock().unwrap();
        guard.ready.pop_front().map(|mut item| {
            item.attempts += 1;
            let q_arc = Arc::clone(&self.0);
            drop(guard);
            QueueMsgHandle(Arc::new(Mutex::new(QueueMsgInner {
                queue: q_arc,
                item: Some(item),
                settled: false,
            })))
        })
    }
}

pub struct QueueMsgInner {
    pub queue: Arc<Mutex<QueueState>>,
    pub item: Option<QueuedItem>,
    pub settled: bool,
}

impl QueueMsgInner {
    pub fn reject_into_queue(&mut self) {
        if !self.settled {
            self.settled = true;
            if let Some(item) = self.item.take()
                && let Ok(mut q) = self.queue.lock()
            {
                if item.attempts >= q.max_attempts {
                    q.dlq.push(item);
                } else {
                    q.requeued += 1;
                    q.ready.push_back(item);
                }
            }
        }
    }

    pub fn ack(&mut self) -> Result<(), String> {
        if self.settled {
            return Err("queue_ack: el mensaje ya fue confirmado".into());
        }
        self.settled = true;
        self.item = None;
        let mut q = self.queue.lock().unwrap();
        q.acked += 1;
        Ok(())
    }
}

impl Drop for QueueMsgInner {
    fn drop(&mut self) {
        self.reject_into_queue();
    }
}

#[derive(Clone)]
pub struct QueueMsgHandle(pub Arc<Mutex<QueueMsgInner>>);
