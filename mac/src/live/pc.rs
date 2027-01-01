//! How busy the PC is, for the open chats card: processor, memory and disk. It sleeps until
//! the card opens, looks every two seconds while it is open, and sleeps again.
use super::Hub;
use std::sync::mpsc::{Receiver, RecvTimeoutError::Timeout};
use std::time::Duration;

const FIRST: Duration = Duration::from_millis(300); // the processor needs two looks
const EVERY: Duration = Duration::from_secs(2);

/// Whole numbers, so the card is only drawn again when one of them changed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pc {
    pub cpu: Option<u32>, // percent, None before the first two looks
    pub memory: (u32, u32), // GB in use, GB in all
    pub disk: (u32, u32),
}

pub fn run(hub: &Hub, orders: Receiver<bool>) {
    let show = |cpu| {
        let (memory, disk) = (memory(), disk());
        hub.live(|l| l.pc = Some(Pc { cpu, memory, disk }));
    };
    show(None); // so the row has its place before the first time it opens
    while let Ok(open) = orders.recv() {
        let (Ok(mut sys), mut wait) = (sysinfo::System::new(), FIRST) else { continue };
        if open {
            sys.refresh_cpu_usage();
        }
        while open && orders.recv_timeout(wait) == Err(Timeout) {
            sys.refresh_cpu_usage();
            show(Some(sys.global_cpu_usage().clamp(0.0, 100.0).round() as u32));
            wait = EVERY;
        }
    }
}

fn gb(bytes: u64) -> u32 {
    (bytes as f64 / f64::from(1 << 30)).round() as u32
}

fn memory() -> (u32, u32) {
    let Ok(mut sys) = sysinfo::System::new() else { return (0, 0) };
    sys.refresh_memory();
    (gb(sys.used_memory()), gb(sys.total_memory()))
}

fn disk() -> (u32, u32) {
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else { return (0, 0) };
    let root = std::path::Path::new(if cfg!(windows) { "C:\\" } else { "/" });
    let Some(d) = disks.iter().find(|d| d.mount_point() == root) else { return (0, 0) };
    (gb(d.total_space().saturating_sub(d.available_space())), gb(d.total_space()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, mpsc::channel};
    use std::time::Instant;

    #[test]
    fn it_looks_only_while_the_card_is_open() {
        let hub = Hub::new().unwrap();
        let (tell, orders) = channel();
        let h: Arc<Hub> = hub.clone();
        let t = std::thread::spawn(move || run(&h, orders));
        let until = |want: &dyn Fn(Option<Pc>) -> bool| {
            let t = Instant::now();
            while !want(hub.look(|d| d.live.pc)) {
                assert!(t.elapsed() < Duration::from_secs(5), "{:?}", hub.look(|d| d.live.pc));
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        until(&|p| p.is_some());
        let p = hub.look(|d| d.live.pc).unwrap();
        assert!(p.cpu.is_none() && p.memory.0 > 0 && p.memory.0 <= p.memory.1 && p.disk.0 > 0 && p.disk.0 <= p.disk.1, "{p:?}");
        // still closed, so nothing is measured
        std::thread::sleep(FIRST * 2);
        assert_eq!(hub.look(|d| d.live.pc).unwrap().cpu, None);
        tell.send(true).unwrap();
        until(&|p| p.is_some_and(|p| p.cpu.is_some()));
        // closed again, what it says now stays
        tell.send(false).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        hub.live(|l| l.pc = None);
        std::thread::sleep(EVERY + FIRST);
        assert_eq!(hub.look(|d| d.live.pc), None);
        drop(tell);
        t.join().unwrap();
    }
}
