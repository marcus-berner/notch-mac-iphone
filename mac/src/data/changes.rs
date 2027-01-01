//! Which files changed in a folder, by name. The list grows while nobody asks, so one look
//! every now and then misses nothing. A list that ran over says so, and then everything has
//! to be looked at.
use crate::sys::{Bell, Result, no};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher, event::{ModifyKind, RenameMode}};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The names below the folder. True for one that is new there, made or moved in.
pub type Names = BTreeMap<String, bool>;

#[derive(Default)]
struct List {
    names: Names,
    size: usize,
    over: bool,
}

pub struct Changes {
    dir: PathBuf,
    bell: Bell,
    list: Arc<Mutex<List>>,
    _watch: RecommendedWatcher, // it stops when this goes
}

impl Changes {
    /// `room` is how many bytes of names fit between two looks, a name takes 12 and 2 a letter.
    pub fn open(dir: &Path, deep: bool, room: usize) -> Result<Changes> {
        let real = dir.canonicalize()?; // a Mac tells the real path, also for a folder behind a link
        let (bell, list) = (Bell::default(), Arc::new(Mutex::new(List::default())));
        let (b, l, root) = (bell.clone(), list.clone(), real.clone());
        let mut watch = notify::recommended_watcher(move |e: notify::Result<Event>| {
            let mut g = l.lock().unwrap_or_else(|e| e.into_inner());
            match e {
                Ok(e) if e.need_rescan() => g.over = true,
                Ok(e) => {
                    if matches!(e.kind, EventKind::Access(_)) {
                        return;
                    }
                    let last = e.paths.len().saturating_sub(1);
                    for (i, p) in e.paths.iter().enumerate() {
                        let Ok(name) = p.strip_prefix(&root) else { continue };
                        let new = match e.kind {
                            EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(RenameMode::To | RenameMode::Any)) => true,
                            EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => i == last,
                            _ => false,
                        };
                        let name = name.to_string_lossy().into_owned();
                        if name.is_empty() {
                            continue;
                        }
                        if !g.names.contains_key(&name) {
                            g.size += 12 + 2 * name.len();
                        }
                        *g.names.entry(name).or_default() |= new;
                    }
                }
                Err(_) => g.over = true,
            }
            if g.size > room {
                (g.names, g.size, g.over) = (Names::new(), 0, true);
            }
            if g.over || !g.names.is_empty() {
                drop(g);
                b.ring();
            }
        })
        .map_err(no)?;
        let how = if deep { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
        watch.watch(&real, how).map_err(no)?;
        Ok(Changes { dir: real, bell, list, _watch: watch })
    }

    /// Rings while there is something to take.
    pub fn bell(&self) -> Bell {
        self.bell.clone()
    }

    /// Everything since the last look, None when the list ran over. An error means the folder went away.
    pub fn take(&mut self) -> Result<Option<Names>> {
        self.bell.heard(); // before the files are read, so a change during the read rings again
        if !self.dir.is_dir() {
            return Err(no("the folder went away"));
        }
        let was = std::mem::take(&mut *self.list.lock().unwrap_or_else(|e| e.into_inner()));
        Ok((!was.over).then_some(was.names))
    }
}
