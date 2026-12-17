use libspa::{param::ParamType, pod::Pod, utils::dict::DictRef};

use pipewire::{
    channel::{self},
    device::Device,
    metadata::Metadata,
    node::{Node, NodeInfo},
    proxy::Listener,
    registry::{GlobalObject, RegistryRc, RegistryWeak},
    spa::sys::SPA_TYPE_OBJECT_Props,
    types::ObjectType,
};

use crate::pw_backend::{
    object::{
        device::{DeviceEntryInfo, DeviceEntryState},
        metadata::MetadataEntryState,
        node::NodeEntryState,
    },
    volume::{VolumeProps, ser_object},
};

pub use crate::pw_backend::{
    event::{MsgFromBackend, MsgToBackend},
    object::{self, TrackedEntry, TrackedObject},
};
use std::{
    collections::HashMap,
    sync::{Arc, mpsc::Sender as SenderStd},
};

pub struct MixerBackend {
    registry: RegistryRc,
    tx: channel::Sender<MsgToBackend>,
    external_tx: SenderStd<MsgFromBackend>,
    tracked_objects: HashMap<u32, TrackedEntry>,
}

impl MixerBackend {
    fn track_object(&mut self, mut object: TrackedObject) {
        let proxy = object.proxy();
        let id = proxy.id();

        let sender = self.tx.clone();
        let proxy_listener = proxy
            .add_listener_local()
            .error(|seq, id, msg| {
                eprintln!("Proxy error: seq {seq} id {id} message {msg}");
                dbg!(seq, id, msg);
            })
            .removed(move || {
                sender
                    .send(MsgToBackend::_ObjectRemoved(id))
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
        self.track_object(object::TrackedObject::node(node, id));
    }
    pub fn register_metadata(&mut self, metadata: Metadata, id: u32) {
        self.track_object(object::TrackedObject::metadata(metadata, id));
    }

    pub fn handle_global(
        &mut self,
        global: &GlobalObject<&DictRef>,
    ) -> Result<(), pipewire::Error> {
        let id = global.id;
        match global.type_ {
            ObjectType::Node => {
                let node: Node = self.registry.bind(global)?;

                self.register_node(node, id);
            }
            ObjectType::Metadata => {
                self.register_metadata(self.registry.bind(global)?, id);
            }
            ObjectType::Device => {
                let device: Device = self.registry.bind(global)?;
                self.track_object(object::TrackedObject::Device(object::device::DeviceEntry {
                    proxy: device,
                    state: DeviceEntryState {
                        route: None,
                        info: Arc::new(DeviceEntryInfo {
                            id: None,
                            props: HashMap::new(),
                        }),
                    },
                    proxy_id: id,
                    global_id: None,
                }));
            }
            _ => {}
        };
        Ok(())
    }

    pub fn handle_event(&mut self, event: MsgToBackend) {
        match event {
            MsgToBackend::_NodeEvent(id, _) => {
                // We need to pass related routes to the node or give it read access to the backend.
                // Volume/mute props for a sink/source should be set on the Route (device)
                // if physical device exists (these param changes should propogate to the node??)
                // otherwise we set the node's params.
                //
                // see https://github.com/PipeWire/wireplumber/blob/master/modules/module-mixer-api.c#L439
                //
                // I didn't the Backend to have to know implementation specific details, but since
                // it owns the hashmap with all the nodes, we will have either expose it to the
                let msg = self
                    .tracked_objects
                    .get_mut(&id)
                    .and_then(|entry| entry.object.handle_event(event));
                if let Some(msg) = msg {
                    let _ = self.external_tx.send(msg);
                }
            }
            MsgToBackend::_MetadataEvent(id, _) => {
                let msg = self
                    .tracked_objects
                    .get_mut(&id)
                    .and_then(|entry| entry.object.handle_event(event));
                if let Some(msg) = msg {
                    let _ = self.external_tx.send(msg);
                }
            }
            MsgToBackend::_ObjectRemoved(id) => {
                self.tracked_objects.remove(&id);
                _ = self.external_tx.send(MsgFromBackend::ObjectRemoved(id));
            }
            MsgToBackend::QueryNode(id) => {
                let resp = self
                    .tracked_objects
                    .get(&id)
                    .and_then(|entry| match &entry.object {
                        TrackedObject::Node(node) => Some(node.state()),
                        _ => None,
                    });

                _ = self
                    .external_tx
                    .send(MsgFromBackend::QueryNodeResp(id, resp));
            }
            MsgToBackend::ListMetadata => {
                let items: Vec<(u32, MetadataEntryState)> = self
                    .tracked_objects
                    .iter()
                    .filter_map(|(id, entry)| match &entry.object {
                        TrackedObject::Metadata(node) => Some((*id, node.state.clone())),
                        _ => None,
                    })
                    .collect();
                let _ = self
                    .external_tx
                    .send(MsgFromBackend::ListMetadataResp(items));
            }
            MsgToBackend::ListDevice => {
                let items: Vec<(u32, DeviceEntryState)> = self
                    .tracked_objects
                    .iter()
                    .filter_map(|(id, entry)| match &entry.object {
                        TrackedObject::Device(node) => Some((*id, node.state.clone())),
                        _ => None,
                    })
                    .collect();
                let _ = self.external_tx.send(MsgFromBackend::ListDeviceResp(items));
            }
            MsgToBackend::ListNode => {
                let items: Vec<(u32, NodeEntryState)> = self
                    .tracked_objects
                    .iter()
                    .filter_map(|(id, entry)| match &entry.object {
                        TrackedObject::Node(node) => Some((*id, node.state())),
                        _ => None,
                    })
                    .collect();
                let _ = self.external_tx.send(MsgFromBackend::ListNodeResp(items));
            }
            MsgToBackend::ObserveNode(id) => {
                if let Some(entry) = self.tracked_objects.get_mut(&id) {
                    if let TrackedObject::Node(obj) = &mut entry.object {
                        obj.observed.set(true);
                    };
                } else {
                    println!("Node not found!")
                }
            }
            MsgToBackend::_DeviceEvent(id, evt) => {
                if let Some(entry) = self.tracked_objects.get_mut(&id)
                    && let TrackedObject::Device(device) = &mut entry.object
                {
                    device.handle_event(evt);
                }
            }
            MsgToBackend::SetVolume(id, props) => {
                self.handle_set_volume(id, props);
            }
        };
    }
    pub fn handle_set_volume(&self, id: u32, props: VolumeProps) {
        let Some(entry) = self.tracked_objects.get(&id) else {
            eprintln!("Object not found with id {id}");
            return;
        };

        match &entry.object {
            TrackedObject::Device(_obj) => {
                // obj.state.info.props.clone();
            }
            TrackedObject::Node(entry) => {
                let found_device =
                    entry
                        .info
                        .clone()
                        .and_then(|info| info.device_id)
                        .and_then(|dev_id| {
                            self.tracked_objects
                                .iter()
                                .find_map(|(_, v)| match &v.object {
                                    TrackedObject::Device(dev) => {
                                        dev.global_id.is_some_and(|id| id == dev_id).then_some(dev)
                                    }
                                    _ => None,
                                })
                        });
                if let Some(device) = found_device {
                    match ser_object(libspa::pod::Object {
                        type_: SPA_TYPE_OBJECT_Props,
                        id: ParamType::Route.as_raw(),
                        properties: props.into_pod_props(),
                    }) {
                        Ok(bytes) => {
                            let Some(pod) = Pod::from_bytes(&bytes) else {
                                // this shoudn't happen
                                let msg = "Unable to set volume. Pod was empty";
                                _ = self.external_tx.send(MsgFromBackend::Error(Arc::from(msg)));
                                return;
                            };
                            device
                                .proxy
                                .set_param(ParamType::Route, SPA_TYPE_OBJECT_Props, pod);
                        }
                        Err(e) => {
                            let msg = format!(
                                "Unable to set volume. Error encountered while serializing props {e}"
                            );
                            let _ = self.external_tx.send(MsgFromBackend::Error(Arc::from(msg)));
                        }
                    };
                }
            }
            TrackedObject::Metadata(_) => {
                eprintln!("Cannot set volume on Metadata object!");
            }
        }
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
struct TrackedProxyEntry {
    listeners: Vec<Box<dyn Listener>>,
    proxy: TrackedObject,
}
enum TrackedObjectEntry {
    Device(DeviceEntry),
    Metadata(MetadataEntryState),
    Node(NodeEntryState),
}

struct ObjectManager {
    proxies: HashMap<u32, TrackedProxyEntry>,
    entries: HashMap<u32, TrackedObjectEntry>,
}
struct NodeEntry {
    proxy_id: u32,
    global_id: u32,
    info: NodeInfo,
    volume: Option<VolumeProps>,
}

struct DeviceEntry {
    proxy_id: u32,
    global_id: u32,
    routes: HashMap<u32, VolumeProps>,
}

struct NodeGlobalId(u32);
enum VolumeTarget {
    Node(NodeGlobalId),
    Route { device_id: u32, route_index: u32 },
}
struct MixerState {
    proxy_id: u32,
    global_id: u32,
    volume_target: VolumeTarget,
    volume: VolumeProps,
}
