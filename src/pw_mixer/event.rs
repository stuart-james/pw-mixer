use crate::pw_mixer::{
    device::{DeviceEntryInfo, DeviceRouteProps},
    error::AppError,
    metadata::MetadataChange,
    mixer::MixerState,
    node::NodeInfo,
    object_manager::{DeviceEntry, NodeEntry},
    volume::VolumeProps,
};

#[derive(Debug, Clone)]
pub enum PwObjectEvent {
    NodeParam {
        proxy_id: u32,
        props: VolumeProps,
    },
    NodeInfo {
        proxy_id: u32,
        info: NodeInfo,
    },
    DeviceRoute {
        proxy_id: u32,
        props: DeviceRouteProps,
    },
    DeviceInfo {
        proxy_id: u32,
        info: DeviceEntryInfo,
    },
    Metadata {
        proxy_id: u32,
        msg: MetadataChange,
    },
    // Error(AppError),
    Removed(u32),
}

#[derive(Debug, Clone)]
pub enum PwCommand {
    ListNodes(u32),
    ListDevices(u32),
    GetDeviceRoutes(u32),
    GetNode(u32),
    GetDevice(u32),
    GetVolume(u32),
    SetVolume(u32, VolumeProps),
    Graph(u32),
}

#[derive(Debug, Clone)]
pub enum PwBackendEvent {
    Object(PwObjectEvent),
    Command(PwCommand),
}

pub struct VolumeChanged(pub u32, pub MixerState);
pub struct ListNodesResp(pub Vec<NodeEntry>);
pub struct ListDevicesResp(pub Vec<DeviceEntryInfo>);
pub struct GetNodeResp(pub u32, pub Option<NodeEntry>);
pub struct GetDeviceResp(pub u32, pub Option<DeviceEntryInfo>);
pub struct GetVolumeResp(pub u32, pub Option<VolumeProps>);
pub struct SetVolumeResp(pub u32, pub Result<(), AppError>);
pub struct GraphResp(pub Vec<(DeviceEntryInfo, Vec<NodeEntry>)>);
pub struct GetDeviceRoutesResp(pub u32, pub Option<Vec<DeviceRouteProps>>);
pub struct ErrorResp(pub u32, pub AppError);
pub struct DefaultSinkChanged(pub Option<u32>);
pub struct DefaultSourceChanged(pub Option<u32>);

pub enum MixerEvent {
    GetNodeResp(GetNodeResp),
    VolumeChanged(VolumeChanged),
    Error(ErrorResp),
    Removed(u32),
    ListNodesResp(u32, ListNodesResp),
    ListDevicesResp(u32, ListDevicesResp),
    GetDeviceResp(GetDeviceResp),
    GetDeviceRoutesResp(GetDeviceRoutesResp),
    GetVolumeResp(GetVolumeResp),
    SetVolumeResp(SetVolumeResp),
    GraphResp(u32, GraphResp),
    DefaultSinkChanged(DefaultSinkChanged),
    DefaultSourceChanged(DefaultSourceChanged),
}

pub trait EventPayload<T>: Sized {
    fn extract(event: &T) -> Option<&Self>;
}

pub enum ObjectChange {
    DeviceRoute(u32),
    NodeParam(u32),
    NodeInfo(u32),
    Metadata(u32),
    Error(u32),
    Removed(u32),
}
