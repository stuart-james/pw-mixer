use crate::pw_mixer::{
    backend::{DeviceEntry, NodeEntry, VolumeTarget},
    device::{DeviceEntryInfo, DeviceRouteProps},
    error::AppError,
    metadata::MetadataChange,
    node::NodeInfo,
    volume::VolumeProps,
};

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
    Error(AppError),
    Removed(u32),
}

pub enum PwCommand {
    ListNodes,
    ListDevices,
    GetNode(u32),
    GetDevice(u32),
    GetVolume(u32),
    SetVolume(u32, VolumeProps),
}

pub enum PwBackendEvent {
    Object(PwObjectEvent),
    Command(PwCommand),
}
pub enum MixerEvent {
    Removed(u32),
    VolumeChanged(u32, VolumeProps),
    ListNodesResp(Vec<NodeEntry>),
    ListDevicesResp(Vec<DeviceEntryInfo>),
    GetNodeResp(u32, Option<NodeEntry>),
    GetDeviceResp(u32, Option<DeviceEntryInfo>),
    GetVolumeResp(u32, Option<VolumeProps>),
    SetVolumeResp(u32, Result<(), AppError>),
}

pub enum ObjectChange {
    DeviceRoute(u32),
    NodeParam(u32),
    NodeInfo(u32),
    Metadata(u32),
    Error(u32),
    Removed(u32),
}
