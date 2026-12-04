// Copyright The pipewire-rs Contributors.
// SPDX-License-Identifier: MIT
use pipewire::{self as pw};
use std::sync::mpsc::channel;
use std::thread;

mod audio_state;
mod pw_loop;
use crate::audio_state::AudioChangeEvent::{
    DefaultSink, DefaultSource, NodeParamChange, NodeRemoved, SinkDetected, SourceDetected,
    StreamDetected,
};
use crate::audio_state::{NodeCmd, NodeKind};
use audio_state::AudioState;
use pw_loop::{MessageToPw, pw_thread};
// node entries
// media.class

fn main() -> Result<(), pw::Error> {
    pw::init();

    let (tx, rx) = channel::<audio_state::AudioChangeEvent>();
    let (pw_tx, pw_rx) = pw::channel::channel::<MessageToPw>();

    let pw_thread_tx = pw_tx.clone();
    thread::spawn(move || {
        pw_thread(pw_rx, pw_thread_tx, tx).unwrap();
    });

    let mut state = AudioState::new();

    for msg in rx {
        match msg {
            StreamDetected(_) => {
                // TODO do we need this?
            }
            SourceDetected(src) => {
                state.sources.insert(src.id, src);
            }
            SinkDetected(sink) => {
                let &_id = &sink.proxy_id;
                state.sinks.insert(sink.id, sink);
                println!("Sendig cmd");
                _ = pw_tx.send(MessageToPw::Cmd(_id, NodeCmd::ChannelVolume((0.9, 0.9))));
            }
            NodeRemoved(id) => {
                state.sinks.remove(&id);
                state.sources.remove(&id);
            }
            DefaultSink(sink_name) => {
                state.default_sink = Some(sink_name);
            }
            DefaultSource(source_name) => state.default_source = Some(source_name),
            NodeParamChange((node_id, node_kind, props)) => {
                match node_kind {
                    NodeKind::Sink => {
                        if let Some(sink) = state.sinks.get_mut(&node_id) {
                            sink.props = Some(props)
                        }
                    }
                    NodeKind::Source => {
                        if let Some(src) = state.sources.get_mut(&node_id) {
                            src.props = Some(props)
                        }
                    }
                    NodeKind::Unknown => {
                        println!("Unknown node kind!")
                    }
                };
            }
        }
    }
    _ = pw_tx.send(MessageToPw::Terminate);

    Ok(())
}
