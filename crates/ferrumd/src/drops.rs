//! Files dropped on the window under Wayland, which winit 0.30 does not pass on.
//!
//! A thread shares the connection of winit and has its own queue of events on it. It sleeps until
//! the compositor sends something, says that the window takes files, and passes on their paths.

use std::ffi::OsString;
use std::io::{self, Read};
use std::os::fd::AsFd;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use wayland_client::backend::Backend;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_callback::{self, WlCallback};
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::{DndAction, WlDataDeviceManager};
use wayland_client::protocol::wl_data_offer::{self, WlDataOffer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child,
};
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use winit::window::Window;

use crate::links::percent_bytes;

/// The form in which file managers offer files.
const FILES: &str = "text/uri-list";
/// A list of files longer than this is cut off.
const LIMIT: u64 = 1_000_000;
/// The version of the protocol from which source and target agree on copying or moving.
const WITH_ACTIONS: u32 = 3;
/// How long the end of the program waits for the thread.
const PATIENCE: Duration = Duration::from_millis(500);

/// The connection to the thread that listens for drops.
pub struct Drops {
    pub paths: Receiver<PathBuf>,
    connection: Connection,
    queue: QueueHandle<Listener>,
    /// Disconnected when the thread has ended.
    ended: Receiver<()>,
}

impl Drops {
    /// Starts to listen; `wake` is called after paths were passed on. `None` without Wayland.
    pub fn listen(window: &Window, wake: impl Fn() + Send + 'static) -> Option<Drops> {
        let RawDisplayHandle::Wayland(display) = window.display_handle().ok()?.as_raw() else {
            return None;
        };
        // SAFETY: the display belongs to winit's event loop, which outlives this: `stop` ends the
        // thread before the loop is gone.
        let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, mut events) = registry_queue_init::<Listener>(&connection).ok()?;
        let queue = events.handle();
        let manager: WlDataDeviceManager = globals.bind(&queue, 1..=WITH_ACTIONS, ()).ok()?;
        let seat: WlSeat = globals.bind(&queue, 1..=1, ()).ok()?;
        manager.get_data_device(&seat, &queue, ());
        connection.flush().ok()?;

        let (sender, paths) = mpsc::channel();
        let (running, ended) = mpsc::channel::<()>();
        let mut listener = Listener {
            has_files: false,
            offer: None,
            agreed: false,
            clipboard: None,
            sender,
            wake: Box::new(wake),
            stopped: false,
        };
        thread::spawn(move || {
            let _running = running;
            while !listener.stopped && events.blocking_dispatch(&mut listener).is_ok() {}
        });
        Some(Drops {
            paths,
            connection,
            queue,
            ended,
        })
    }

    /// Ends the thread. The answer to a question to the compositor wakes it.
    pub fn stop(self) {
        self.connection.display().sync(&self.queue, ());
        let _ = self.connection.flush();
        let _ = self.ended.recv_timeout(PATIENCE);
    }
}

/// The state of the thread.
struct Listener {
    /// Whether the offer that is being described contains files.
    has_files: bool,
    /// The files that are held over the window.
    offer: Option<WlDataOffer>,
    /// Whether the source and we agreed on what to do with them.
    agreed: bool,
    /// The content of the clipboard, which nobody here asks for.
    clipboard: Option<WlDataOffer>,
    sender: Sender<PathBuf>,
    wake: Box<dyn Fn() + Send>,
    stopped: bool,
}

impl Listener {
    /// Reads the list of the dropped files and passes it on.
    fn receive(&self, offer: &WlDataOffer, connection: &Connection) -> io::Result<()> {
        let (reader, writer) = io::pipe()?;
        offer.receive(FILES.to_owned(), writer.as_fd());
        connection.flush().map_err(io::Error::other)?;
        // Otherwise the list would never end.
        drop(writer);
        let mut list = Vec::new();
        reader.take(LIMIT).read_to_end(&mut list)?;
        for path in file_paths(&list) {
            let _ = self.sender.send(path);
        }
        (self.wake)();
        Ok(())
    }
}

/// The local files in a list of addresses, one per line.
fn file_paths(list: &[u8]) -> Vec<PathBuf> {
    String::from_utf8_lossy(list)
        .lines()
        .filter_map(|line| {
            // A computer may be named before the path.
            let address = line.trim().strip_prefix("file://")?;
            let path = &address[address.find('/')?..];
            Some(OsString::from_vec(percent_bytes(path)).into())
        })
        .collect()
}

impl Dispatch<WlDataDevice, ()> for Listener {
    fn event(
        state: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        (): &(),
        connection: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { .. } => state.has_files = false,
            wl_data_device::Event::Enter { serial, id, .. } => {
                state.agreed = false;
                if let Some(offer) = &id {
                    offer.accept(serial, state.has_files.then(|| FILES.to_owned()));
                    if state.has_files && offer.version() >= WITH_ACTIONS {
                        offer.set_actions(DndAction::Copy, DndAction::Copy);
                    }
                }
                let files = state.has_files;
                state.offer = id.filter(|offer| {
                    if !files {
                        offer.destroy();
                    }
                    files
                });
            }
            wl_data_device::Event::Leave => {
                if let Some(offer) = state.offer.take() {
                    offer.destroy();
                }
            }
            wl_data_device::Event::Drop => {
                if let Some(offer) = state.offer.take() {
                    let received = state.receive(&offer, connection).is_ok();
                    if received && state.agreed {
                        offer.finish();
                    }
                    offer.destroy();
                }
            }
            wl_data_device::Event::Selection { id } => {
                if let Some(old) = std::mem::replace(&mut state.clipboard, id) {
                    old.destroy();
                }
            }
            _ => {}
        }
    }

    event_created_child!(Listener, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

impl Dispatch<WlDataOffer, ()> for Listener {
    fn event(
        state: &mut Self,
        _: &WlDataOffer,
        event: wl_data_offer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_offer::Event::Offer { mime_type } => state.has_files |= mime_type == FILES,
            // Only sent in the version with actions, as `finish` is only known there.
            wl_data_offer::Event::Action { dnd_action } => {
                state.agreed = dnd_action == WEnum::Value(DndAction::Copy);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlCallback, ()> for Listener {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        _: wl_callback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        state.stopped = true;
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Listener {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for Listener {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: wl_seat::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Listener: WlDataDeviceManager);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_files_are_found_in_a_list_of_addresses() {
        let list = b"# comment\r\nfile:///a%20b/%C3%A4.md\r\nhttps://example.org/c.md\r\n\
                     file://computer/d.md\r\nfile://\r\n";
        let paths = file_paths(list);
        assert_eq!(
            paths,
            [PathBuf::from("/a b/\u{e4}.md"), PathBuf::from("/d.md")]
        );
    }
}
