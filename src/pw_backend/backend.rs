use libspa::utils::dict::DictRef;

use pipewire::{
    channel::{self},
    metadata::Metadata,
    node::{Node},
    registry::{GlobalObject, RegistryRc, RegistryWeak},
    types::ObjectType,
};

use crate::pw_backend::object::node::NodeEntryState;
pub use crate::pw_backend::{
    event::{MsgFromBackend, MsgToBackend},
    object::{self, TrackedEntry, TrackedObject},
};
use std::{collections::HashMap, sync::mpsc::Sender as SenderStd};

pub struct Backend {
    registry: RegistryRc,
    tx: channel::Sender<MsgToBackend>,
    external_tx: SenderStd<MsgFromBackend>,
    tracked_objects: HashMap<u32, TrackedEntry>,
}

impl Backend {
    fn track_object(&mut self, mut object: TrackedObject) {
        let proxy = object.proxy();
        let id = proxy.id();

        let sender = self.tx.clone();
        let proxy_listener = proxy
            .add_listener_local()
            .removed(move || {
                sender
                    .send(MsgToBackend::ObjectRemoved(id))
                    .unwrap_or_else(|_| {
                        eprintln!("Failed to send send object removed msg");
                    });
            })
            .register();

        let obj_listener = object.attach_listeners(id, self.tx.clone());

        let mut entry = TrackedEntry::new(object, id);
        entry.add_proxy_listener(proxy_listener);
        entry.add_listener(obj_listener);
        self.tracked_objects.insert(id, entry);
    }
    fn register_node(&mut self, node: Node, id: u32) {
        self.track_object(object::TrackedObject::new_node(node, id));
    }
    pub fn register_metadata(&mut self, metadata: Metadata, id: u32) {
        self.track_object(object::TrackedObject::new_metadata(metadata, id));
    }
    pub fn handle_global(
        &mut self,
        global: &GlobalObject<&DictRef>,
    ) -> Result<(), pipewire::Error> {
        let id = global.id;
        match global.type_ {
            ObjectType::Node => {
                self.register_node(self.registry.bind(global)?, id);
            }
            ObjectType::Metadata => {
                self.register_metadata(self.registry.bind(global)?, id);
            }
            _ => {}
        };
        Ok(())
    }
    pub fn handle_event(&mut self, event: MsgToBackend) {
        match event {
            MsgToBackend::NodeEvent(id, _) | MsgToBackend::MetadataEvent(id, _) => {
                _ = self
                    .tracked_objects
                    .get_mut(&id)
                    .and_then(|entry| entry.object.handle_event(event))
                    .map(|evt| self.external_tx.send(cvt));
            }
            MsgToBackend::ObjectRemoved(id) => {
                self.tracked_objects.remove(&id);
                _ = self.external_tx.send(MsgFromBackend::ObjectRemoved(id));
            }
            MsgToBackend::QueryNode(id) => {
                let obj = self
                    .tracked_objects
                    .get(&id)
                    .and_then(|entry| match &entry.object {
                        TrackedObject::Node(node) => Some(node.state.clone()),
                        _ => None,
                    });
                _ = self
                    .external_tx
                    .send(MsgFromBackend::QueryNodeResp(id, obj));
            }
            MsgToBackend::ListNodes => {
                let items: Vec<(u32, NodeEntryState)> = self
                    .tracked_objects
                    .iter()
                    .filter_map(|(id, entry)| match &entry.object {
                        TrackedObject::Node(entry) => Some((*id, entry.state.clone())),
                        _ => None,
                    })
                    .collect();
                let _ = self.external_tx.send(MsgFromBackend::ListNodeResp(items));
            }
            MsgToBackend::SetParam(id, _) => {
                if let Some(entry) = self.tracked_objects.get_mut(&id) {
                    entry.object.handle_event(event);
                }
            }
        };
    }

    pub fn new(
        tx: channel::Sender<MsgToBackend>,
        external_tx: SenderStd<MsgFromBackend>,
        registry: RegistryWeak,
    ) -> Self {
        let registry = registry.upgrade().unwrap();
        Self {
            registry,
            tx,
            external_tx,
            tracked_objects: HashMap::new(),
        }
    }
}
