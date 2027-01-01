//! Every thread gets a name. Windows shows it to tools that count who wakes up (wakes.py),
//! and a crash in the log says which one it was.
use std::thread::{Builder, JoinHandle};

pub fn spawn<T: Send + 'static>(name: &str, what: impl FnOnce() -> T + Send + 'static) -> JoinHandle<T> {
    Builder::new().name(name.into()).spawn(what).expect("Windows gives a new thread")
}
