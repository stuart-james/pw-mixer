use crate::pw_mixer::event::{ErrorResp, VolumeChanged};

use super::{
    device::{DeviceEntryInfo, DeviceRouteProps, add_device_listener},
    event as evt,
    metadata::add_metadata_listener,
    mixer::{Mixer, MixerState},
    node::add_node_listener,
    object_manager::{
        DeviceEntry, MetadataEntry, NodeEntry, ObjectManager, TrackedProxy, TrackedProxyEntry,
    },
};

use libspa::{param::ParamType, utils};

use pipewire::{
    channel::Sender,
    device::Device,
    metadata::Metadata,
    node::Node,
    proxy::{Listener, Proxy, ProxyT},
    registry::{GlobalObject, RegistryRc},
    types::ObjectType,
};
use std::sync::mpsc;

pub struct Backend {
    objects: ObjectManager,
    mixer: Mixer,
    registry: RegistryRc,
    pw_tx: Sender<evt::PwBackendEvent>,
    tx: mpsc::Sender<evt::MixerEvent>,
}

impl Backend {
    pub fn new(
        registry: RegistryRc,
        pw_tx: Sender<evt::PwBackendEvent>,
        tx: mpsc::Sender<evt::MixerEvent>,
    ) -> Self {
        Self {
            objects: ObjectManager::new(),
            mixer: Mixer::new(),
            registry,
            pw_tx,
            tx,
        }
    }
    pub fn attach_removed_callback(&self, proxy: &Proxy, id: u32) -> Box<dyn Listener> {
        let sender = self.pw_tx.clone();
        let listener = proxy
            .add_listener_local()
            .removed(move || {
                _ = sender.send(evt::PwBackendEvent::Object(
                    super::event::PwObjectEvent::Removed(id),
                ))
            })
            .register();
        Box::new(listener)
    }
    pub fn handle_global(
        &mut self,
        global: &GlobalObject<&utils::dict::DictRef>,
    ) -> Result<(), pipewire::Error> {
        let id = global.id;
        let proxy = match global.type_ {
            ObjectType::Metadata => {
                let metadata: Metadata = self.registry.bind(global)?;
                let listener = add_metadata_listener(id, &metadata, self.pw_tx.clone());
                Some(TrackedProxyEntry {
                    listeners: vec![
                        listener,
                        self.attach_removed_callback(metadata.upcast_ref(), id),
                    ],
                    proxy: TrackedProxy::Metadata(metadata, MetadataEntry::new()),
                })
            }
            ObjectType::Device => {
                let device: Device = self.registry.bind(global)?;
                let listener = add_device_listener(id, &device, self.pw_tx.clone());
                device.subscribe_params(&[ParamType::Route]);
                Some(TrackedProxyEntry {
                    listeners: vec![
                        listener,
                        self.attach_removed_callback(device.upcast_ref(), id),
                    ],
                    proxy: TrackedProxy::Device(device, DeviceEntry::new(id)),
                })
            }
            ObjectType::Node => {
                let node: Node = self.registry.bind(global)?;
                let listener = add_node_listener(id, &node, self.pw_tx.clone());
                node.subscribe_params(&[ParamType::Props]);
                Some(TrackedProxyEntry {
                    listeners: vec![
                        listener,
                        self.attach_removed_callback(node.upcast_ref(), id),
                    ],
                    proxy: TrackedProxy::Node(node, NodeEntry::new(id)),
                })
            }
            _ => None,
        };

        if let Some(proxy) = proxy {
            self.objects.register_proxy(id, proxy);
        }
        Ok(())
    }
    pub fn handle_event(&mut self, event: evt::PwBackendEvent) {
        use evt::MixerEvent as ME;
        use evt::PwCommand as PWC;
        match event {
            evt::PwBackendEvent::Object(obj_evt) => match self.objects.handle_event(obj_evt) {
                Some(evt::ObjectChange::Removed(id)) => {
                    let _ = self.tx.send(ME::Removed(id));
                }
                Some(evt::ObjectChange::NodeParam(proxy_id)) => {
                    match self.mixer.on_node_param_changed(proxy_id, &self.objects) {
                        Ok(Some(state)) => {
                            let _ = self
                                .tx
                                .send(ME::VolumeChanged(VolumeChanged(proxy_id, state.clone())));
                        }
                        Err(e) => {
                            let _ = self.tx.send(ME::Error(ErrorResp(proxy_id, e)));
                        }
                        _ => {}
                    }
                }
                Some(evt::ObjectChange::NodeInfo(proxy_id)) => {
                    _ = self.mixer.on_node_info_changed(proxy_id, &self.objects);
                }
                Some(evt::ObjectChange::Metadata(id)) => {
                    let changes = self.mixer.handle_metadata(id, &self.objects);
                    if let Some(msg) = changes.0 {
                        self.tx.send(msg).unwrap();
                    }
                    if let Some(msg) = changes.1 {
                        self.tx.send(msg).unwrap();
                    }
                }
                _ => {}
            },
            evt::PwBackendEvent::Command(cmd) => {
                let msg = match cmd {
                    PWC::ListDevices(seq) => {
                        ME::ListDevicesResp(seq, evt::ListDevicesResp(self.objects.list_devices()))
                    }
                    PWC::ListNodes(seq) => {
                        ME::ListNodesResp(seq, evt::ListNodesResp(self.objects.list_nodes()))
                    }
                    PWC::SetVolume(id, vol) => ME::SetVolumeResp(evt::SetVolumeResp(
                        id,
                        self.mixer.set_volume(id, vol, &self.objects),
                    )),
                    PWC::GetVolume(id) => {
                        let resp = self.mixer.get_volume(id, &self.objects);
                        ME::GetVolumeResp(evt::GetVolumeResp(id, resp))
                    }
                    PWC::GetNode(id) => ME::GetNodeResp(evt::GetNodeResp(
                        id,
                        self.objects.get_node(&id).map(|(_, n)| n.clone()),
                    )),
                    PWC::GetDevice(id) => ME::GetDeviceResp(evt::GetDeviceResp(
                        id,
                        self.objects.get_device(&id).and_then(|n| n.info.clone()),
                    )),
                    PWC::GetDeviceRoutes(id) => {
                        let routes: Option<Vec<DeviceRouteProps>> = self
                            .objects
                            .get_device(&id)
                            .map(|dev| dev.routes.values().cloned().collect());
                        ME::GetDeviceRoutesResp(evt::GetDeviceRoutesResp(id, routes))
                    }
                    PWC::Graph(seq) => {
                        let mut out: Vec<(DeviceEntryInfo, Vec<NodeEntry>)> = Vec::new();
                        for device in self.objects.list_devices() {
                            if let Some(nodes) = self.objects.get_device_nodes(&device.id) {
                                out.push((device.clone(), nodes.cloned().collect()));
                            }
                        }
                        ME::GraphResp(seq, evt::GraphResp(out))
                    }
                };
                let _ = self.tx.send(msg);
            }
        };
    }
}
