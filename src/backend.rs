use crate::MixerMsgFrom::DefaultSourceChanged;
use crate::mixer_cmd;

use super::event::{ErrorResp, VolumeChanged};

use super::{
    device::{DeviceEntryInfo, DeviceRouteProps, add_device_listener},
    event as evt,
    metadata::add_metadata_listener,
    mixer::Mixer,
    node::add_node_listener,
    object_manager::{
        DeviceEntry, MetadataEntry, NodeEntry, ObjectManager, TrackedEntryKind, TrackedObjectEntry,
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
                Some(TrackedObjectEntry {
                    listeners: vec![
                        listener,
                        self.attach_removed_callback(metadata.upcast_ref(), id),
                    ],
                    object: TrackedEntryKind::Metadata(metadata, MetadataEntry::new()),
                })
            }
            ObjectType::Device => {
                let device: Device = self.registry.bind(global)?;
                let listener = add_device_listener(id, &device, self.pw_tx.clone());
                device.subscribe_params(&[ParamType::Route]);
                Some(TrackedObjectEntry {
                    listeners: vec![
                        listener,
                        self.attach_removed_callback(device.upcast_ref(), id),
                    ],
                    object: TrackedEntryKind::Device(device, DeviceEntry::new(id)),
                })
            }
            ObjectType::Node => {
                let node: Node = self.registry.bind(global)?;
                let listener = add_node_listener(id, &node, self.pw_tx.clone());
                node.subscribe_params(&[ParamType::Props]);
                Some(TrackedObjectEntry {
                    listeners: vec![
                        listener,
                        self.attach_removed_callback(node.upcast_ref(), id),
                    ],
                    object: TrackedEntryKind::Node(node, NodeEntry::new(id)),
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
        use evt::MixerCommand as PWC;
        use evt::MixerEvent as ME;
        match event {
            evt::PwBackendEvent::Object(obj_evt) => match self.objects.handle_event(obj_evt) {
                Some(evt::ObjectChange::DeviceRoute(dev_id, route_dev)) => {
                    let changed =
                        self.mixer
                            .reconcile_device_node_state(&dev_id, &route_dev, &self.objects);
                    for item in changed {
                        let _ = self.tx.send(ME::VolumeChanged(VolumeChanged(item.clone())));
                    }
                }
                Some(evt::ObjectChange::Removed(id)) => {
                    let _ = self.tx.send(ME::Removed(id));
                }
                Some(evt::ObjectChange::NodeParam(proxy_id)) => {
                    match self.mixer.on_node_param_changed(proxy_id, &self.objects) {
                        Ok(Some(state)) => {
                            let _ = self
                                .tx
                                .send(ME::VolumeChanged(VolumeChanged(state.clone())));
                        }
                        Err(e) => {
                            let _ = self.tx.send(ME::Error(ErrorResp(proxy_id, e)));
                        }
                        _ => {}
                    }
                }
                Some(evt::ObjectChange::NodeInfo(proxy_id)) => {
                    match self.mixer.on_node_info_changed(proxy_id, &self.objects) {
                        Ok(Some((state, true))) => self
                            .tx
                            .send(ME::MixerNodeAdded {
                                state: state.clone(),
                                info: self
                                    .objects
                                    .get_node(&state.id)
                                    .and_then(|(_, node)| node.info.clone())
                                    .expect("Node should be registered and have info"),
                            })
                            .unwrap(),
                        Err(e) => self
                            .tx
                            .send(ME::Error(evt::ErrorResp(proxy_id, e)))
                            .unwrap(),
                        _ => {}
                    }
                }
                Some(evt::ObjectChange::Metadata(id)) => {
                    let (sink, source) = self.mixer.handle_metadata(id, &self.objects);
                    println!("Metadata Event");
                    if sink {
                        self.tx.send(ME::DefaultSinkChanged).unwrap()
                    }
                    if source {
                        self.tx.send(ME::DefaultSourceChanged).unwrap()
                    }
                }
                _ => {}
            },
            evt::PwBackendEvent::Command(cmd) => {
                let msg = match cmd {
                    PWC::EnumMixer(seq) => ME::EnumMixerResp(
                        seq,
                        evt::EnumMixerResp(self.mixer.cache.values().cloned().collect()),
                    ),
                    PWC::ListDevices(seq) => ME::ListDevicesResp(
                        seq,
                        evt::ListDevicesResp(self.objects.list_devices().cloned().collect()),
                    ),
                    PWC::ListNodes(seq) => ME::ListNodesResp(
                        seq,
                        evt::ListNodesResp(self.objects.list_nodes().cloned().collect()),
                    ),
                    PWC::GetVolumeProps(id) => ME::GetVolumePropsResp(evt::GetVolumePropsResp(
                        id,
                        self.mixer.get_volume_state(id).cloned(),
                    )),
                    PWC::SetVolumeProps(id, vol) => {
                        ME::SetVolumePropsResp(evt::SetVolumePropsResp(
                            id,
                            self.mixer.set_volume_props(id, vol, &self.objects),
                        ))
                    }
                    PWC::SetVolume { id, volume, mute } => ME::SetVolumeResp(evt::SetVolumeResp(
                        id,
                        self.mixer.set_volume(id, volume, mute, &self.objects),
                    )),
                    PWC::GetVolume(id) => {
                        ME::GetVolumeResp(evt::GetVolumeResp(id, self.mixer.get_volume(id)))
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
