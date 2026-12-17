use std::sync::Arc;

use crate::pw_backend::object::device::{DeviceEntryState, DeviceEventMsg};
use crate::pw_backend::object::metadata::MetadataEntryState;
use crate::pw_backend::object::node::{NodeChangeEvent, NodeEntryState, NodeEventMsg};
use crate::pw_backend::volume::VolumeProps;

pub enum MsgToBackend {
    // Internal backend msgs
    _NodeEvent(u32, NodeEventMsg),
    _DeviceEvent(u32, DeviceEventMsg),
    _MetadataEvent(u32, MetadataEntryState),
    _ObjectRemoved(u32),

    // Public
    QueryNode(u32),
    ListNode,
    ListMetadata,
    ListDevice,
    ObserveNode(u32),
    SetVolume(u32, VolumeProps),
    //QueryNodeParams(u32),
    //QueryDefaultSink(Arc<str>),
    //QueryDefultSource(Arc<str>),

    // SetParam(u32, NodeProps),

    //CmdChannelVol(f32, f32),
    //CmdVolume(f32),
    //CmdNodeMute(bool)
}

#[allow(unused)]
pub enum MsgFromBackend {
    Error(Arc<str>),
    Metadata(MetadataEntryState),
    Node(NodeChangeEvent),
    ObjectRemoved(u32),
    QueryNodeResp(u32, Option<NodeEntryState>),

    ListNodeResp(Vec<(u32, NodeEntryState)>),
    ListDeviceResp(Vec<(u32, DeviceEntryState)>),
    ListMetadataResp(Vec<(u32, MetadataEntryState)>),
}
