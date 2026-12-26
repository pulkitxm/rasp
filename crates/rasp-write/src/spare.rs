use std::hint::black_box;
use std::io;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::thread::{Builder, scope};

const SPARE: usize = 2;
const BLOCK: usize = 64;
pub(crate) const USUAL_STACK: usize = 2 << 20;

pub fn can_start(threads: usize) -> io::Result<()> {
    crate::has_space_for(threads + SPARE, USUAL_STACK)?;
    let gate = Mutex::new(());
    scope(|scope| {
        let shut = gate.lock().unwrap_or_else(PoisonError::into_inner);
        let mut running = Vec::with_capacity(threads + SPARE);
        let started = [threads, SPARE].into_iter().try_for_each(|count| {
            let (ready, all_ready) = channel();
            for _ in 0..count {
                let (gate, ready) = (&gate, ready.clone());
                let thread = Builder::new().spawn_scoped(scope, || wait(gate, ready))?;
                running.push(thread);
            }
            drop(ready);
            _ = all_ready.recv();
            Ok(())
        });
        drop(shut);
        for thread in running {
            _ = thread.join();
        }
        started
    })
}

fn wait(gate: &Mutex<()>, ready: Sender<()>) {
    let block = black_box(vec![0_u8; BLOCK]);
    drop(ready);
    drop(gate.lock().unwrap_or_else(PoisonError::into_inner));
    drop(block);
}
