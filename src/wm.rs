//! Turns Metal's window manager (`tiler.rs`) on and off, as the settings tell, and takes to it what
//! the bar and the dock ask. While it is off there are no workspaces.
use crate::hub::Wm;
use crate::{keys, settings, tiler};
use crate::keys::Do;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// `focus --workspace NAME` and `focus --container-id ID`
pub fn command(text: String) {
    if let Some(n) = text.strip_prefix("focus --workspace ").and_then(|n| n.parse::<usize>().ok()) {
        tiler::tell(Do::Space(n.saturating_sub(1).min(crate::tree::SPACES - 1)));
    } else if let Some(id) = text.strip_prefix("focus --container-id ").and_then(|n| n.parse().ok()) {
        tiler::tell(Do::Reach(id));
    }
}

/// For as long as the program runs. Also looks whether `keys.txt` is another
pub fn follow(state: Arc<Mutex<Option<Wm>>>, dirty: Sender<()>) {
    std::thread::spawn(move || {
        loop {
            match (settings::now().tiles, tiler::on()) {
                (true, false) => {
                    let (state, dirty) = (state.clone(), dirty.clone());
                    tiler::start(move |wm| {
                        let mut old = state.lock().unwrap();
                        if *old != wm {
                            *old = wm;
                            let _ = dirty.send(());
                        }
                    });
                }
                (false, true) => tiler::stop(),
                _ => {}
            }
            keys::look();
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}
