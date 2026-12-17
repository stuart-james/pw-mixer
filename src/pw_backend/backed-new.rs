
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
