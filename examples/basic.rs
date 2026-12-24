use pw_mixer::MixerMsgFrom::VolumeChanged;
use pw_mixer::{MixerMsgFrom, MixerMsgTo, VolumeProps, start_mixer_backend};
use std::io::{self, Write, stdout};
use std::sync::mpsc::{self, channel};
use std::thread;
use std::time::Duration;

fn main() {
    let (pw_tx, pw_rx) = pw::channel::channel::<PwBackendEvent>();
    let (tx, rx) = channel();
    let backend_sender = pw_tx.clone();
    _ = thread::spawn(|| {
        start_mixer_backend(pw_rx, backend_sender, tx).expect("thread to start");
    });

    while let Ok(msg) = rx.recv() {
      match msg {
        MixerMsgFrom::VolumeChanged(vol) => {
        }
      };
    }
}
