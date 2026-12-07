use libspa::{
    param::ParamType,
    pod::{self, Pod, Property},
};

use libspa::pod::{Object, object, property};
use pipewire::{self as pw, channel::Sender, node::Node, proxy::Listener};

use crate::pw_backend::MsgToBackend;

type ParamSeq = i32;

#[allow(unused)]
#[derive(Debug)]
pub enum NodeEventMsg {
    ParamChange(NodeProps, ParamSeq),
    InfoChange(NodeInfo),
    SetParam(NodeProps),
}

#[allow(unused)]
#[derive(Debug, Clone)]
pub enum NodeKind {
    Sink,
    Source,
    Stream(String),
}

#[allow(unused)]
#[derive(Debug, Clone, Copy)]
pub struct NodeProps {
    pub volume: Option<f32>,
    pub channel_volume: Option<(f32, f32)>,
    pub muted: Option<bool>,
}
#[allow(unused)]
#[derive(Debug, Clone)]
pub struct NodeInfo {
    pub id: u32,
    pub kind: NodeKind,
    pub name: String,
    pub nickname: String,
}

#[derive(Debug, Clone)]
pub struct NodeEntryState {
    pub info: Option<NodeInfo>,
    pub props: Option<NodeProps>,
}

#[allow(unused)]
#[derive(Debug)]
pub struct NodeEntry {
    pub proxy: Node,
    pub state: NodeEntryState,
    pub object_id: u32,
}

pub enum NodeChangeEvent {
    PropsChanged(NodeProps),
    InfoChnaged(NodeInfo),
}

impl NodeEntry {
    pub fn handle_event(&mut self, msg: NodeEventMsg) -> Option<NodeChangeEvent> {
        match msg {
            NodeEventMsg::SetParam(props) => {
                let obj = build_param_pod(props);
                let values = pw::spa::pod::serialize::PodSerializer::serialize(
                    std::io::Cursor::new(Vec::new()),
                    &pw::spa::pod::Value::Object(obj),
                )
                .unwrap()
                .0
                .into_inner();
                self.proxy.set_param(
                    pw::spa::param::ParamType::Props,
                    0,
                    pw::spa::pod::Pod::from_bytes(&values).unwrap(),
                );
                None
            }
            NodeEventMsg::ParamChange(props, _) => {
                if let Some(curr_props) = &mut self.state.props {
                    let mut changed = false;
                    if let Some(muted) = props.muted {
                        curr_props.muted = Some(muted);
                        changed = true;
                    };
                    if let Some(chan_vol) = props.channel_volume {
                        curr_props.channel_volume = Some(chan_vol);
                        changed = true;
                    };
                    if let Some(vol) = props.volume {
                        curr_props.volume = Some(vol);
                        changed = true;
                    }
                    if changed {
                        Some(NodeChangeEvent::PropsChanged(curr_props.clone()))
                    } else {
                        None
                    }
                } else {
                    self.state.props = Some(props.clone());
                    Some(NodeChangeEvent::PropsChanged(props))
                }
            }
            NodeEventMsg::InfoChange(info) => {
                self.state.info = Some(info.clone());
                Some(NodeChangeEvent::InfoChnaged(info))
            }
        }
    }
    pub fn attach_listener(&self, id: u32, sender: Sender<MsgToBackend>) -> Box<dyn Listener> {
        let param_sender = sender.clone();
        let listener = self
            .proxy
            .add_listener_local()
            .info(move |_info| {
                if let Some(node_info) = proces_node_info(_info) {
                    let _ = sender.send(MsgToBackend::NodeEvent(
                        id,
                        NodeEventMsg::InfoChange(node_info),
                    ));
                }
            })
            .param(move |_seq, type_id, _index, _next, param| {
                if let Some(props) = process_node_param(type_id, param) {
                    let _ = param_sender.send(MsgToBackend::NodeEvent(
                        id,
                        NodeEventMsg::ParamChange(props, _seq),
                    ));
                }
            })
            .register();

        self.proxy.subscribe_params(&[ParamType::Props]);
        Box::new(listener)
    }
}

fn process_node_param(id: ParamType, param: Option<&Pod>) -> Option<NodeProps> {
    if id != pw::spa::param::ParamType::Props {
        return None;
    }

    let obj = match pw::spa::pod::deserialize::PodDeserializer::deserialize_from::<pod::Value>(
        param?.as_bytes(),
    ) {
        Ok((_, libspa::pod::Value::Object(v))) => v,
        Ok(_) => return None,
        Err(e) => {
            eprintln!("Error deserializing pod {:?}", e);
            return None;
        }
    };

    let mut props = NodeProps {
        volume: None,
        channel_volume: None,
        muted: None,
    };
    for prop in obj.properties.iter() {
        if prop.key == libspa::sys::SPA_PROP_channelVolumes
            && let pod::Value::ValueArray(pod::ValueArray::Float(v)) = &prop.value
            && let Some(left) = v.first()
            && let Some(right) = v.get(1)
        {
            props.channel_volume = Some((*left, *right));
        }

        if prop.key == libspa::sys::SPA_PROP_volume
            && let pod::Value::Float(vol) = prop.value
        {
            props.volume = Some(vol)
        }
        if prop.key == libspa::sys::SPA_PROP_mute
            && let pod::Value::Bool(muted) = prop.value
        {
            props.muted = Some(muted)
        }
    }
    Some(props)
}

fn proces_node_info(info: &pw::node::NodeInfoRef) -> Option<NodeInfo> {
    let mut media_class: Option<&str> = None;
    let mut name: Option<&str> = None;
    let mut nickname: Option<&str> = None;
    let mut app_name: Option<&str> = None;

    for (key, value) in info.props()?.iter() {
        match key {
            "media.class" => media_class = Some(value),
            "node.name" => name = Some(value),
            "node.nick" => nickname = Some(value),
            "application.name" => app_name = Some(value),
            _ => {}
        }
    }
    let kind = match media_class {
        Some("Audio/Sink") => NodeKind::Sink,
        Some("Audio/Source") => NodeKind::Source,
        Some("Stream/Input/Audio") => NodeKind::Stream(app_name?.into()),
        Some(_) | None => return None,
    };

    Some(NodeInfo {
        id: info.id(),
        name: name?.into(),
        nickname: nickname?.into(),
        kind,
    })
}

pub fn set_node_props(id: u32, msg: NodeProps) -> MsgToBackend {
    MsgToBackend::NodeEvent(id, NodeEventMsg::SetParam(msg))
}

pub struct SpaProp(pub u32);

impl SpaProp {
    pub const CHANNEL_VOLUME: Self = Self(libspa::sys::SPA_PROP_channelVolumes);
    pub const VOLUME: Self = Self(libspa::sys::SPA_PROP_volume);
    pub const MUTE: Self = Self(libspa::sys::SPA_PROP_mute);

    pub fn as_raw(&self) -> u32 {
        self.0
    }
}

pub fn build_param_pod(props: NodeProps) -> Object {
    let mut properties: Vec<Property> = Vec::new();
    if let Some(channel_vols) = props.channel_volume {
        properties.push(property!(
            SpaProp::CHANNEL_VOLUME,
            ValueArray,
            libspa::pod::ValueArray::Float(vec![channel_vols.0, channel_vols.1])
        ))
    }
    if let Some(volume) = props.volume {
        properties.push(property!(SpaProp::VOLUME, Float, volume));
    }
    if let Some(muted) = props.muted {
        properties.push(property!(SpaProp::MUTE, Bool, muted));
    }
    Object {
        type_: libspa::utils::SpaTypes::ObjectParamProps.0,
        id: ParamType::Props.0,
        properties,
    }
}

pub fn volume_prop(volume: f32) -> Object {
    object!(
        libspa::utils::SpaTypes::ObjectParamProps,
        ParamType::Props,
        property!(SpaProp::VOLUME, Float, volume)
    )
}

pub fn channel_volume_prop(channel_vols: (f32, f32)) -> Object {
    object!(
        libspa::utils::SpaTypes::ObjectParamProps,
        ParamType::Props,
        property!(
            SpaProp::CHANNEL_VOLUME,
            ValueArray,
            libspa::pod::ValueArray::Float(vec![channel_vols.0, channel_vols.1])
        )
    )
}

pub fn mute_prop(muted: bool) -> Object {
    object!(
        libspa::utils::SpaTypes::ObjectParamProps,
        ParamType::Props,
        property!(SpaProp::MUTE, Bool, muted)
    )
}
