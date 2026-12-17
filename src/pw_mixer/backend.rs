use super::{
    device::{DeviceRouteProps, add_device_listener},
    error::{AppError, ErrorKind},
    event::{PwBackendEvent, PwObjectEvent},
    metadata::add_metadata_listener,
    node::{NodeInfo, add_node_listener},
    volume::VolumeProps,
};
use crate::pw_mixer::{
    device::DeviceEntryInfo,
    event::{MixerEvent, ObjectChange, PwCommand},
    metadata::MetadataChange,
};

use libspa::{
    param::ParamType,
    pod::{Object, Pod, Value, serialize::PodSerializer},
    sys,
    utils::dict::DictRef,
};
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
use std::{collections::HashMap, sync::Arc};

#[derive(Debug, Clone)]
pub struct NodeEntry {
    proxy_id: u32,
    info: Option<NodeInfo>,
    volume: Option<VolumeProps>,
}
impl NodeEntry {
    pub fn new(proxy_id: u32) -> Self {
        Self {
            proxy_id,
            info: None,
            volume: None,
        }
    }
}

#[derive(Debug)]
pub struct DeviceEntry {
    routes: HashMap<i32, DeviceRouteProps>,
    proxy_id: u32,
    info: Option<DeviceEntryInfo>,
}
impl DeviceEntry {
    pub fn new(proxy_id: u32) -> Self {
        Self {
            routes: HashMap::new(),
            proxy_id,
            info: None,
        }
    }
}
pub struct MetadataEntry {
    default_source: Option<Arc<str>>,
    default_sink: Option<Arc<str>>,
}
impl MetadataEntry {
    pub fn new() -> Self {
        Self {
            default_source: None,
            default_sink: None,
        }
    }
}
struct TrackedProxyEntry {
    listeners: Vec<Box<dyn Listener>>,
    proxy: TrackedProxy,
}
enum TrackedProxy {
    Metadata(Metadata, MetadataEntry),
    Node(Node, NodeEntry),
    Device(Device, DeviceEntry),
}
impl TrackedProxy {
    pub fn as_node(&self) -> Option<(&Node, &NodeEntry)> {
        match self {
            Self::Node(p, e) => Some((p, e)),
            _ => None,
        }
    }
    pub fn as_node_entry_mut(&mut self) -> Option<&mut NodeEntry> {
        match self {
            Self::Node(_, e) => Some(e),
            _ => None,
        }
    }
    pub fn as_metadata(&self) -> Option<(&Metadata, &MetadataEntry)> {
        match self {
            Self::Metadata(p, e) => Some((p, e)),
            _ => None,
        }
    }
    pub fn as_metadata_mut(&mut self) -> Option<&mut MetadataEntry> {
        match self {
            Self::Metadata(_, e) => Some(e),
            _ => None,
        }
    }
    pub fn as_device_entry_mut(&mut self) -> Option<&mut DeviceEntry> {
        match self {
            Self::Device(_, e) => Some(e),
            _ => None,
        }
    }
    pub fn as_device(&self) -> Option<(&Device, &DeviceEntry)> {
        match self {
            Self::Device(p, e) => Some((p, e)),
            _ => None,
        }
    }
}

struct ObjectManager {
    objects: HashMap<u32, TrackedProxyEntry>,
}
pub fn object_not_found_err(id: &u32) -> AppError {
    AppError {
        kind: ErrorKind::NotFoundError,
        message: format!("Object event subject could not be found with id {id}"),
        source: None,
    }
}

impl ObjectManager {
    pub fn new() -> Self {
        Self {
            objects: HashMap::new(),
        }
    }
    pub fn get_node_mut(&mut self, id: &u32) -> Option<&mut NodeEntry> {
        self.objects.get_mut(id)?.proxy.as_node_entry_mut()
    }
    pub fn get_device_mut(&mut self, id: &u32) -> Option<&mut DeviceEntry> {
        self.objects.get_mut(id)?.proxy.as_device_entry_mut()
    }
    pub fn get_node(&self, id: &u32) -> Option<(&Node, &NodeEntry)> {
        self.objects.get(id).and_then(|entry| match &entry.proxy {
            TrackedProxy::Node(node, obj) => Some((node, obj)),
            _ => None,
        })
    }
    pub fn list_nodes(&self) -> Vec<NodeEntry> {
        self.objects
            .iter()
            .filter_map(|(_, item)| item.proxy.as_node().map(|(_, entry)| entry).cloned())
            .collect()
    }
    pub fn list_devices(&self) -> Vec<DeviceEntryInfo> {
        self.objects
            .iter()
            .filter_map(|(_, item)| {
                item.proxy
                    .as_device()
                    .and_then(|(_, entry)| entry.info.clone())
            })
            .collect()
    }
    pub fn get_device(&self, id: &u32) -> Option<&DeviceEntry> {
        self.objects.get(id).and_then(|obj| match &obj.proxy {
            TrackedProxy::Device(_, device) => Some(device),
            _ => None,
        })
    }
    pub fn get_medatadata(&self, id: &u32) -> Option<&MetadataEntry> {
        self.objects.get(id).and_then(|obj| match &obj.proxy {
            TrackedProxy::Metadata(_, metadata) => Some(metadata),
            _ => None,
        })
    }
    pub fn get_metadata_mut(&mut self, id: &u32) -> Option<&mut MetadataEntry> {
        self.objects.get_mut(id)?.proxy.as_metadata_mut()
    }

    pub fn get_device_with_global_id(&self, device_id: &u32) -> Option<(&Device, &DeviceEntry)> {
        self.objects
            .iter()
            .find_map(|(_, entry)| match &entry.proxy {
                TrackedProxy::Device(device, obj) => obj
                    .info
                    .as_ref()
                    .and_then(|info| (&info.id == device_id).then_some((device, obj))),
                _ => None,
            })
    }

    pub fn get_device_route(
        &self,
        device_id: &u32,
        route_index: &i32,
    ) -> Option<&DeviceRouteProps> {
        self.get_device_with_global_id(device_id)?
            .1
            .routes
            .get(route_index)
    }
    pub fn get_device_nodes(&self, proxy_id: &u32) -> Option<impl Iterator<Item = &NodeEntry>> {
        let Some(device_info) = self
            .get_device(&proxy_id)
            .and_then(|device| device.info.as_ref())
        else {
            return None;
        };
        let ids = self.objects.iter().filter_map(|(_, obj)| {
            obj.proxy.as_node().and_then(|(_, entry)| {
                if let Some(info) = entry.info.as_ref()
                    && info.id == device_info.id
                {
                    Some(entry)
                } else {
                    None
                }
            })
        });
        Some(ids)
    }
    pub fn handle_event(&mut self, event: PwObjectEvent) -> Option<ObjectChange> {
        use ObjectChange as OC;
        use PwObjectEvent as OE;
        match event {
            OE::NodeParam { proxy_id, props } => {
                if let Some(obj) = self.get_node_mut(&proxy_id) {
                    if obj.volume.as_ref().is_some_and(|v| v == &props) {
                        None
                    } else {
                        obj.volume = Some(props);
                        Some(OC::NodeParam(proxy_id))
                    }
                } else {
                    None
                }
            }

            OE::NodeInfo { proxy_id, info } => {
                if let Some(obj) = self.get_node_mut(&proxy_id) {
                    obj.info = Some(info);
                    Some(OC::NodeInfo(proxy_id))
                } else {
                    None
                }
            }
            OE::Metadata { proxy_id, msg } => {
                if let Some(entry) = self.get_metadata_mut(&proxy_id) {
                    match msg {
                        MetadataChange::DefaultSink(v) => entry.default_sink = v,
                        MetadataChange::DefaultSource(v) => entry.default_source = v,
                        MetadataChange::AllKeysCleared => {
                            entry.default_source = None;
                            entry.default_sink = None
                        }
                    }
                    Some(OC::Metadata(proxy_id))
                } else {
                    None
                }
            }
            OE::DeviceInfo { proxy_id, info } => {
                if let Some(entry) = self.get_device_mut(&proxy_id) {
                    entry.info = Some(info);
                }
                None
            }
            OE::DeviceRoute { proxy_id, props } => {
                if let Some(index) = props.index
                    && let Some(entry) = self.get_device_mut(&proxy_id)
                {
                    if entry
                        .routes
                        .get(&index)
                        .is_some_and(|route| route == &props)
                    {
                        None
                    } else {
                        entry.routes.insert(index, props);
                        Some(OC::DeviceRoute(proxy_id))
                    }
                } else {
                    None
                }
            }
            OE::Removed(id) => {
                self.objects.remove(&id);
                None
            }
            OE::Error(_) => None,
        }
    }

    pub fn register_proxy(&mut self, id: u32, entry: TrackedProxyEntry) {
        self.objects.insert(id, entry);
    }
}

pub enum VolumeTarget {
    Node { node_id: u32 },
    Route { device_id: u32, route_index: i32 },
}
struct MixerState {
    proxy_id: u32,
    volume_target: VolumeTarget,
    volume: VolumeProps,
}

struct Mixer {
    cache: HashMap<u32, MixerState>,
}
impl Mixer {
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
        }
    }
    pub fn resolve_device_state_change(
        &mut self,
        proxy_id: &u32,
        objects: &ObjectManager,
    ) -> Option<impl Iterator<Item = (u32, MixerState)>> {
        let changed_nodes = objects.get_device_nodes(proxy_id)?.filter_map(|node| {
            self._resolve_node_state(node, objects)
                .map(|state| (*proxy_id, state))
        });
        Some(changed_nodes)
    }
    pub fn resolve_node_target(&self, node_id: u32, node_entry: &NodeEntry) -> VolumeTarget {
        if let Some(info) = &node_entry.info
            && let Some(device_id) = info.device_id
            && let Some(route_index) = info.card_profile_device
        {
            VolumeTarget::Route {
                device_id,
                route_index,
            }
        } else {
            VolumeTarget::Node { node_id }
        }
    }
    pub fn set_volume(
        &self,
        id: u32,
        vol: VolumeProps,
        objects: &ObjectManager,
    ) -> Result<(), AppError> {
        let entry = objects.get_node(&id).ok_or(AppError::new(
            ErrorKind::NotFoundError,
            "Node not found while setting volume".into(),
            None,
        ))?;

        let target = self.resolve_node_target(id, entry.1);
        match target {
            VolumeTarget::Node { node_id: _ } => {
                let object = libspa::pod::Object {
                    type_: sys::SPA_TYPE_OBJECT_Props,
                    id: ParamType::Props.as_raw(),
                    properties: vol.to_pod_props(),
                };

                let bytes = PodSerializer::serialize(
                    std::io::Cursor::new(Vec::new()),
                    &Value::Object(object),
                )
                .map(|(bytes, _)| bytes.into_inner())
                .map_err(|e| {
                    AppError::new(
                        ErrorKind::PodSerializationError,
                        format!("unable to serialize object {}", e.to_string()),
                        None,
                    )
                })?;
                let pod = Pod::from_bytes(&bytes).ok_or(AppError {
                    kind: ErrorKind::PodSerializationError,
                    message: "empty pod".to_string(),
                    source: None,
                })?;
                entry.0.set_param(ParamType::Props, 0, pod);
            }
            VolumeTarget::Route {
                device_id,
                route_index,
            } => {
                if let Some((device, entry)) = objects.get_device_with_global_id(&device_id)
                    && let Some(volume) = entry
                        .routes
                        .get(&route_index)
                        .and_then(|route| route.volume.as_ref())
                {
                    let object = libspa::pod::Object {
                        type_: sys::SPA_TYPE_OBJECT_Props,
                        id: ParamType::Route.as_raw(),
                        properties: volume.to_pod_props(),
                    };
                    let bytes = PodSerializer::serialize(
                        std::io::Cursor::new(Vec::new()),
                        &Value::Object(object),
                    )
                    .map(|(bytes, _)| bytes.into_inner())
                    .map_err(|e| {
                        AppError::new(
                            ErrorKind::PodSerializationError,
                            format!("unable to serialize object {}", e.to_string()),
                            None,
                        )
                    })?;
                    let pod = Pod::from_bytes(&bytes).ok_or(AppError {
                        kind: ErrorKind::PodSerializationError,
                        message: "empty pod".to_string(),
                        source: None,
                    })?;
                    device.set_param(ParamType::Route, 0, pod);
                }
            }
        }
        Ok(())
    }
    pub fn resolve_node_state(
        &mut self,
        node_id: u32,
        objects: &ObjectManager,
    ) -> Option<MixerState> {
        if let Some((_, node)) = objects.get_node(&node_id) {
            self._resolve_node_state(node, objects)
        } else {
            None
        }
    }
    fn _resolve_node_state(
        &mut self,
        node: &NodeEntry,
        objects: &ObjectManager,
    ) -> Option<MixerState> {
        let volume_target = self.resolve_node_target(node.proxy_id, node);
        let volume = match volume_target {
            VolumeTarget::Node { node_id: _ } => node.volume.clone()?,
            VolumeTarget::Route {
                device_id,
                route_index,
            } => objects
                .get_device_route(&device_id, &route_index)?
                .volume
                .clone()?,
        };
        self.cache.insert(
            node.proxy_id,
            MixerState {
                proxy_id: node.proxy_id,
                volume_target,
                volume,
            },
        )
    }
}
pub fn serialize_pod_object(object: Object) -> Result<Vec<u8>, AppError> {
    PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &Value::Object(object))
        .map(|(bytes, _)| bytes.into_inner())
        .map_err(|e| {
            AppError::new(
                ErrorKind::PodSerializationError,
                format!("unable to serialize object {}", e.to_string()),
                None,
            )
        })
}

pub struct Backend {
    objects: ObjectManager,
    mixer: Mixer,
    registry: RegistryRc,
    pw_tx: Sender<PwBackendEvent>,
    tx: mpsc::Sender<MixerEvent>,
}

impl Backend {
    pub fn new(
        registry: RegistryRc,
        pw_tx: Sender<PwBackendEvent>,
        tx: mpsc::Sender<MixerEvent>,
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
                _ = sender.send(PwBackendEvent::Object(
                    super::event::PwObjectEvent::Removed(id),
                ))
            })
            .register();
        Box::new(listener)
    }
    pub fn handle_global(
        &mut self,
        global: &GlobalObject<&DictRef>,
    ) -> Result<(), pipewire::Error> {
        let id = global.id;
        let proxy = match global.type_ {
            ObjectType::Metadata => {
                let metadata: Metadata = self.registry.bind(&global)?;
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
                let device: Device = self.registry.bind(&global)?;
                let listener = add_device_listener(id, &device, self.pw_tx.clone());
                Some(TrackedProxyEntry {
                    listeners: vec![
                        listener,
                        self.attach_removed_callback(device.upcast_ref(), id),
                    ],
                    proxy: TrackedProxy::Device(device, DeviceEntry::new(id)),
                })
            }
            ObjectType::Node => {
                let node: Node = self.registry.bind(&global)?;
                let listener = add_node_listener(id, &node, self.pw_tx.clone());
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
    pub fn handle_event(&mut self, event: PwBackendEvent) {
        match event {
            PwBackendEvent::Object(obj_evt) => match self.objects.handle_event(obj_evt) {
                Some(ObjectChange::Removed(id)) => {
                    let _ = self.tx.send(MixerEvent::Removed(id));
                }
                Some(ObjectChange::NodeParam(proxy_id)) => {
                    if let Some(state) = self.mixer.resolve_node_state(proxy_id, &self.objects) {
                        let _ = self
                            .tx
                            .send(MixerEvent::VolumeChanged(proxy_id, state.volume));
                    }
                }
                Some(ObjectChange::DeviceRoute(proxy_id)) => {
                    if let Some(changed_nodes) = self
                        .mixer
                        .resolve_device_state_change(&proxy_id, &self.objects)
                    {
                        for (id, state) in changed_nodes {
                            let _ = self.tx.send(MixerEvent::VolumeChanged(id, state.volume));
                        }
                    }
                }

                _ => {}
            },
            PwBackendEvent::Command(cmd) => {
                let msg = match cmd {
                    PwCommand::ListDevices => {
                        MixerEvent::ListDevicesResp(self.objects.list_devices())
                    }
                    PwCommand::ListNodes => MixerEvent::ListNodesResp(self.objects.list_nodes()),
                    PwCommand::SetVolume(id, vol) => {
                        MixerEvent::SetVolumeResp(id, self.mixer.set_volume(id, vol, &self.objects))
                    }
                    PwCommand::GetVolume(id) => {
                        let resp = self.mixer.cache.get(&id);
                        MixerEvent::GetVolumeResp(id, resp.map(|state| state.volume.clone()))
                    }
                    PwCommand::GetNode(id) => MixerEvent::GetNodeResp(
                        id,
                        self.objects.get_node(&id).map(|(_, n)| n.clone()),
                    ),
                    PwCommand::GetDevice(id) => MixerEvent::GetDeviceResp(
                        id,
                        self.objects.get_device(&id).and_then(|n| n.info.clone()),
                    ),
                };
                let _ = self.tx.send(msg);
            }
        };
    }
}
