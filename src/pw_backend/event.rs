use crate::pw_backend::object::metadata::MetadataEntryState;
use crate::pw_backend::object::node::{NodeChangeEvent, NodeEntryState, NodeEventMsg, NodeProps};

pub enum MsgToBackend {
    NodeEvent(u32, NodeEventMsg),
    MetadataEvent(u32, MetadataEntryState),
    ObjectRemoved(u32),

    QueryNode(u32),
    ListNodes,
    //QueryNodeParams(u32),
    //QueryDefaultSink(Arc<str>),
    //QueryDefultSource(Arc<str>),

    SetParam(u32, NodeProps),
    
    //CmdChannelVol(f32, f32),
    //CmdVolume(f32),
    //CmdNodeMute(bool)
}

pub enum MsgFromBackend {
    Metadata(MetadataEntryState),
    Node(NodeChangeEvent),
    ObjectRemoved(u32),
    QueryNodeResp(u32, Option<NodeEntryState>),
    ListNodeResp(Vec<(u32, NodeEntryState)>),
    //QueryNodeParamsResp(u32),
    //QueryDefaultSinkResp(Arc<str>),
    //QueryDefultSourceResp(Arc<str>),
}
