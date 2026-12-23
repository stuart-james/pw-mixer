use super::{device::DeviceRouteProps, event::PwObjectEvent, node::NodeInfo, volume::VolumeProps};
use crate::pw_mixer::{device::DeviceEntryInfo, event::ObjectChange, metadata::MetadataChange};

use pipewire::{device::Device, metadata::Metadata, node::Node, proxy::Listener};
use std::{collections::HashMap, sync::Arc};
#[derive(Debug, Clone)]

pub struct NodeEntry {
    pub proxy_id: u32,
    pub info: Option<NodeInfo>,
    pub volume: Option<VolumeProps>,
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
    pub routes: HashMap<i32, DeviceRouteProps>,
    pub id: u32,
    pub info: Option<DeviceEntryInfo>,
}
impl DeviceEntry {
    pub fn new(id: u32) -> Self {
        Self {
            routes: HashMap::new(),
            id,
            info: None,
        }
    }
}
pub struct MetadataEntry {
    pub default_source: Option<Arc<str>>,
    pub default_sink: Option<Arc<str>>,
}
impl MetadataEntry {
    pub fn new() -> Self {
        Self {
            default_source: None,
            default_sink: None,
        }
    }
}
pub struct TrackedProxyEntry {
    pub listeners: Vec<Box<dyn Listener>>,
    pub proxy: TrackedProxy,
}
pub enum TrackedProxy {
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

pub struct ObjectManager {
    objects: HashMap<u32, TrackedProxyEntry>,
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
            .values()
            .filter_map(|item| item.proxy.as_node().map(|(_, entry)| entry).cloned())
            .collect()
    }
    pub fn list_devices(&self) -> Vec<DeviceEntryInfo> {
        self.objects
            .values()
            .filter_map(|item| {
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

    pub fn get_device_nodes(&self, proxy_id: &u32) -> Option<impl Iterator<Item = &NodeEntry>> {
        let device = self
            .objects
            .get(proxy_id)
            .and_then(|tracked| tracked.proxy.as_device())?
            .1;
        let nodes = self.objects.values().filter_map(|obj| {
            obj.proxy.as_node().and_then(|(_, entry)| {
                let info = entry.info.as_ref()?;
                let route_device =
                    (info.device_id? == device.id).then_some(info.card_profile_device?)?;
                device.routes.get(&route_device).map(|_| entry)
            })
        });
        Some(nodes)
    }
    pub fn handle_event(&mut self, event: PwObjectEvent) -> Option<ObjectChange> {
        use ObjectChange as OC;
        use PwObjectEvent as OE;
        match event {
            OE::NodeParam { proxy_id, props } => {
                if props.is_not_empty()
                    && let Some(obj) = self.get_node_mut(&proxy_id)
                {
                    if let Some(vol) = obj.volume.as_ref()
                        && vol != &props
                    {
                        obj.volume = Some(vol.to_merged(&props));
                        Some(OC::NodeParam(proxy_id))
                    } else if obj.volume.is_none() {
                        obj.volume = Some(props);
                        Some(OC::NodeParam(proxy_id))
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            OE::NodeInfo { proxy_id, info } => {
                if let Some(obj) = self.get_node_mut(&proxy_id) {
                    // We may need to merge props instead of replacing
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
                if let Some(device) = props.device
                    && let Some(entry) = self.get_device_mut(&proxy_id)
                {
                    if entry
                        .routes
                        .get(&device)
                        .is_some_and(|route| route == &props)
                    {
                        None
                    } else {
                        entry.routes.insert(device, props);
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
        }
    }
    pub fn register_proxy(&mut self, id: u32, entry: TrackedProxyEntry) {
        self.objects.insert(id, entry);
    }
}
