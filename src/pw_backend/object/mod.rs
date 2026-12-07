pub mod metadata;
pub mod node;
use libspa::pod::{Value, ValueArray, object, property};

use pipewire::{
    channel::Sender,
    metadata::Metadata,
    node::Node,
    proxy::{Listener, Proxy, ProxyListener, ProxyT},
};

use crate::pw_backend::{MsgFromBackend, MsgToBackend};

use metadata::MetadataEntry;
use node::NodeEntry;

use crate::pw_backend::object::metadata::MetadataEntryState;

pub struct TrackedEntry {
    pub listeners: Vec<Box<dyn Listener>>,
    pub object: TrackedObject,
    pub proxy_id: u32,
}

impl TrackedEntry {
    pub fn new(object: TrackedObject, proxy_id: u32) -> Self {
        Self {
            listeners: Vec::new(),
            object,
            proxy_id,
        }
    }
    pub fn add_proxy_listener(&mut self, listener: ProxyListener) {
        self.listeners.push(Box::new(listener));
    }
    pub fn add_listener(&mut self, listener: Box<dyn Listener>) {
        self.listeners.push(listener);
    }
}
#[derive(Debug)]
pub enum TrackedObject {
    Node(NodeEntry),
    Metadata(MetadataEntry),
}

impl TrackedObject {
    pub fn new_node(node: Node, object_id: u32) -> Self {
        Self::Node(NodeEntry {
            proxy: node,
            state: node::NodeEntryState {
                info: None,
                props: None,
            },
            object_id,
        })
    }
    pub fn new_metadata(metadata: Metadata, object_id: u32) -> Self {
        Self::Metadata(MetadataEntry {
            proxy: metadata,
            state: MetadataEntryState {
                default_sink: None,
                default_source: None,
            },
            object_id,
        })
    }
    pub fn proxy(&self) -> &Proxy {
        match self {
            Self::Metadata(entry) => entry.proxy.upcast_ref(),
            Self::Node(entry) => entry.proxy.upcast_ref(),
        }
    }
    pub fn attach_listeners(&mut self, id: u32, sender: Sender<MsgToBackend>) -> Box<dyn Listener> {
        match self {
            Self::Metadata(entry) => entry.attach_listener(id, sender),
            Self::Node(entry) => entry.attach_listener(id, sender),
        }
    }

    // Calls the object event handler passing the event
    // Returns  External Event message from the object event handler
    pub fn handle_event(&mut self, event: MsgToBackend) -> Option<MsgFromBackend> {
        match event {
            MsgToBackend::NodeEvent(_, msg) => {
                if let Self::Node(entry) = self {
                    entry.handle_event(msg).map(MsgFromBackend::Node)
                } else {
                    eprintln!(
                        "Mismatched event passed! The event recived is a NodeEvent, but this is not a NodeEntry!"
                    );
                    None
                }
            }
            MsgToBackend::MetadataEvent(_, msg) => {
                if let Self::Metadata(entry) = self {
                    entry.handle_event(msg).map(MsgFromBackend::Metadata)
                } else {
                    eprintln!(
                        "Mismatched event passed! The event recived is a MetadatEvent, but this is not a MetadataEntry!"
                    );
                    None
                }
            }
            _ => None,
        }
    }
}
