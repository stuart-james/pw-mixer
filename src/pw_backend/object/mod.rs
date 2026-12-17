pub mod device;
pub mod metadata;
pub mod node;

use device::DeviceEntry;
use metadata::MetadataEntry;
use node::NodeEntry;

use crate::pw_backend::{MsgFromBackend, MsgToBackend};
use pipewire::{
    channel::Sender,
    metadata::Metadata,
    node::Node,
    proxy::{Listener, Proxy, ProxyListener, ProxyT},
};

#[allow(unused)]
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
    Device(DeviceEntry),
    Node(NodeEntry),
    Metadata(MetadataEntry),
}

impl TrackedObject {
    pub fn node(node: Node, object_id: u32) -> Self {
        Self::Node(NodeEntry::new(node, object_id))
    }
    pub fn metadata(metadata: Metadata, object_id: u32) -> Self {
        Self::Metadata(MetadataEntry::new(metadata, object_id))
    }
    pub fn proxy(&self) -> &Proxy {
        match self {
            Self::Metadata(entry) => entry.proxy.upcast_ref(),
            Self::Node(entry) => entry.proxy.upcast_ref(),
            Self::Device(entry) => entry.proxy.upcast_ref(),
        }
    }
    pub fn attach_listeners(&mut self, id: u32, sender: Sender<MsgToBackend>) -> Box<dyn Listener> {
        match self {
            Self::Metadata(entry) => entry.attach_listener(id, sender),
            Self::Node(entry) => entry.attach_listener(id, sender),
            Self::Device(entry) => entry.attach_listener(id, sender),
        }
    }

    // Calls the object event handler passing the event
    // Returns  External Event message from the object event handler
    pub fn handle_event(&mut self, event: MsgToBackend) -> Option<MsgFromBackend> {
        match event {
            MsgToBackend::_NodeEvent(_, msg) => {
                if let Self::Node(entry) = self {
                    entry.handle_event(msg).map(MsgFromBackend::Node)
                } else {
                    eprintln!(
                        "Mismatched event passed! The event recived is a NodeEvent, but this is not a NodeEntry!"
                    );
                    None
                }
            }
            MsgToBackend::_MetadataEvent(_, msg) => {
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
    #[allow(unused)]
    pub fn as_node(&self) -> Option<&NodeEntry> {
        match self {
            Self::Node(entry) => Some(entry),
            _ => None,
        }
    }
    #[allow(unused)]
    pub fn as_device(&self) -> Option<&DeviceEntry> {
        match self {
            Self::Device(entry) => Some(entry),
            _ => None,
        }
    }
}
