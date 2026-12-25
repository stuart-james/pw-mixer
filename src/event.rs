use std::{
    fmt::{Display},
    sync::Arc,
};

use crate::{
    VolumeProps,
    device::{DeviceEntryInfo, DeviceRouteProps},
    error::AppError,
    metadata::MetadataChange,
    mixer::{MixerState},
    node::NodeInfo,
    object_manager::NodeEntry,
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
        info: Option<DeviceEntryInfo>,
        params_changed: bool,
    },
    Metadata {
        proxy_id: u32,
        msg: MetadataChange,
    },
    // Error(AppError),
    Removed(u32),
}

#[derive(Debug, Clone)]
pub enum MixerCommand {
    ListNodes(u32),
    ListDevices(u32),
    EnumMixer(u32), 
    GetDeviceRoutes(u32),
    GetNode(u32),
    GetDevice(u32),
    GetVolume(u32),
    GetVolumeProps(u32),
    SetVolumeProps(u32, VolumeProps),
    SetVolume {
        id: u32,
        volume: Option<f32>,
        mute: Option<bool>,
    },
    Graph(u32),
}

#[derive(Debug, Clone)]
pub enum PwBackendEvent {
    Object(PwObjectEvent),
    Command(MixerCommand),
}

pub struct VolumeChanged(pub MixerState);

pub struct ListNodesResp(pub Arc<[NodeEntry]>);
pub struct ListDevicesResp(pub Arc<[DeviceEntryInfo]>);
pub struct GetNodeResp(pub u32, pub Option<NodeEntry>);
pub struct GetDeviceResp(pub u32, pub Option<DeviceEntryInfo>);
pub struct GetVolumePropsResp(pub u32, pub Option<MixerState>);
pub struct SetVolumePropsResp(pub u32, pub Result<(), AppError>);
pub struct SetVolumeResp(pub u32, pub Result<(), AppError>);
pub struct GetVolumeResp(pub u32, pub Option<(f32, bool)>);
pub struct GraphResp(pub Vec<(DeviceEntryInfo, Vec<NodeEntry>)>);
pub struct GetDeviceRoutesResp(pub u32, pub Option<Vec<DeviceRouteProps>>);
pub struct ErrorResp(pub u32, pub AppError);
pub struct DefaultSinkChanged(pub Option<u32>);
pub struct DefaultSourceChanged(pub Option<u32>);
pub struct EnumMixerResp(pub Arc<[MixerState]>);

pub enum MixerEvent {
    GetNodeResp(GetNodeResp),
    VolumeChanged(VolumeChanged),
    Error(ErrorResp),
    Removed(u32),
    ListNodesResp(u32, ListNodesResp),
    ListDevicesResp(u32, ListDevicesResp),
    GetDeviceResp(GetDeviceResp),
    GetDeviceRoutesResp(GetDeviceRoutesResp),
    GetVolumePropsResp(GetVolumePropsResp),
    SetVolumePropsResp(SetVolumePropsResp),
    SetVolumeResp(SetVolumeResp),
    GetVolumeResp(GetVolumeResp),
    GraphResp(u32, GraphResp),
    DefaultSinkChanged(DefaultSinkChanged),
    DefaultSourceChanged(DefaultSourceChanged),
    EnumMixerResp(u32,EnumMixerResp),
    MixerNodeAdded{
      state: MixerState, 
      info: Option<NodeInfo>, 
    },
}

impl Display for VolumeChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
      write!(f, "{}", self.0)
    }
}

pub enum ObjectChange {
    NodeParam(u32),
    DeviceRoute(u32, i32),
    NodeInfo(u32),
    Metadata(u32),
    Removed(u32),
}
