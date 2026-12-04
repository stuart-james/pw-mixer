
#![allow(unused)]

use std::collections::HashMap;

#[derive(Debug)]
pub struct AudioSource {
    pub proxy_id: u32,
    pub label: String,
    pub name: String,
    pub id: u32,
    pub props: Option<NodeProps>,
}

#[derive(Debug)]
pub struct AudioSink {
    pub proxy_id: u32,
    pub label: String,
    pub name: String,
    pub id: u32,
    pub props: Option<NodeProps>,
}

#[derive(Debug)]
pub struct AudioStream {
    pub proxy_id: u32,
    pub application_name: String,
    pub id: u32,
}

#[derive(Debug)]
pub struct AudioState {
    //streams: Vec<AudioSink>,
    pub sources: HashMap<u32, AudioSource>,
    pub sinks: HashMap<u32, AudioSink>,
    pub default_sink: Option<String>,
    pub default_source: Option<String>,
}

#[derive(Debug)]
pub struct NodeProps {
    pub volume: Option<f32>,
    pub channel_volume: Option<(f32, f32)>,
    pub muted: Option<bool>,
}

impl AudioState {
    pub fn new() -> Self {
        Self {
            sources: HashMap::new(),
            sinks: HashMap::new(),
            default_sink: None,
            default_source: None,
        }
    }
}
#[derive(Debug, Clone, Copy)]
pub enum NodeKind {
    Sink,
    Source,
    Unknown,
}

#[derive(Debug)]
pub enum AudioChangeEvent {
    SourceDetected(AudioSource),
    SinkDetected(AudioSink),
    DefaultSource(String),
    DefaultSink(String),
    StreamDetected(AudioStream),
    NodeParamChange((u32, NodeKind, NodeProps)),
    NodeRemoved(u32),
}

#[allow(unused)]
pub enum NodeCmd {
    ChannelVolume((f32, f32)),
    Volume(f32),
    Mute(bool),
}


