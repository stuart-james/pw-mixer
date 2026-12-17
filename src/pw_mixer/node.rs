use std::{collections::HashMap, num::ParseIntError, sync::Arc};

use super::{
    error::{AppError, ErrorKind},
    event::{PwBackendEvent, PwObjectEvent},
    volume::VolumeProps,
};
use libspa::{param::ParamType, pod::deserialize::PodDeserializer, utils::dict::DictRef};
use pipewire::{channel::Sender, node::Node, proxy::Listener, spa::pod::Value};

#[derive(Debug, Clone)]
pub enum NodeKind {
    Sink,
    Source,
    StreamInput,
    StreamOutput,
    Unknown(Arc<str>),
    None,
}
#[allow(unused)]
#[derive(Debug, Clone)]
pub struct NodeInfo {
    pub id: u32,
    pub kind: NodeKind,
    pub name: Option<Arc<str>>,
    pub props: HashMap<Arc<str>, Arc<str>>,
    pub device_id: Option<u32>,
    pub description: Option<Arc<str>>,
    pub card_profile_device: Option<i32>,
    pub application_name: Option<Arc<str>>,
}
impl std::fmt::Display for NodeInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self.name.as_deref().unwrap_or("Unknown Name");
        writeln!(f, "Node Info:")?;
        writeln!(f, " Global ID: {}", self.id)?;
        write!(f, " Name: {name}")?;

        if let Some(s) = self.device_id {
            write!(f, "\n Device ID: {s}")?;
        }
        if let Some(s) = &self.description {
            write!(f, "\n Description: {s}")?;
        }
        if let Some(s) = &self.application_name {
            write!(f, "\n Application name: {s}")?;
        }
        Ok(())
    }
}

pub fn add_node_listener(
    proxy_id: u32,
    node: &Node,
    sender: Sender<PwBackendEvent>,
) -> Box<dyn Listener> {
    let sender_clone = sender.clone();
    let reg = node.add_listener_local().info(move |info| {
        if let Some(info_props) = info.props() {
            let msg = match collect_node_info(info.id(), info_props) {
                Ok(info) => PwObjectEvent::NodeInfo { proxy_id, info },
                Err(e) => PwObjectEvent::Error(e),
            };
            let _ = sender_clone.send(PwBackendEvent::Object(msg));
        }
    });
    let sender_clone = sender.clone();
    let listener = reg
        .param(move |_seq, param_type, _, _, param| {
            if ParamType::Props != param_type {
                return;
            }
            if let Some(param) = param {
                let msg = match PodDeserializer::deserialize_from::<Value>(param.as_bytes())
                    .map_err(|_| {
                        AppError::new(
                            ErrorKind::DeserializeParamError,
                            "unable to deserializing pod object".into(),
                            None,
                        )
                    }) {
                    Ok((_, Value::Object(obj))) => Some(PwObjectEvent::NodeParam {
                        proxy_id,
                        props: VolumeProps::from_pod_object(&obj),
                    }),
                    Err(e) => Some(PwObjectEvent::Error(e)),
                    _ => None,
                };
                if let Some(msg) = msg {
                    let _ = sender_clone.send(PwBackendEvent::Object(msg));
                }
            }
        })
        .register();

    Box::new(listener)
}

fn collect_node_info(id: u32, info_props: &DictRef) -> Result<NodeInfo, AppError> {
    let mut node_info = NodeInfo {
        id,
        name: None,
        kind: NodeKind::None,
        props: HashMap::new(),
        device_id: None,
        card_profile_device: None,
        description: None,
        application_name: None,
    };

    for (key, value) in info_props.iter() {
        match key {
            "node.name" => node_info.name = Some(value.into()),
            "card.profile.device" => {
                let route_id: Result<u32, ParseIntError> = value.parse();
                node_info.card_profile_device = Some(route_id.map_err(|e| {
                    AppError::new(
                        ErrorKind::NodeInfoError,
                        "Unable to parse card.profile.device value into u32".into(),
                        Some(Box::new(e)),
                    )
                })?);
            }
            "node.description" => node_info.description = Some(value.into()),
            "application.name" => node_info.application_name = Some(value.into()),
            "media.class" => {
                node_info.kind = match value {
                    "Audio/Sink" => NodeKind::Sink,
                    "Audio/Source" => NodeKind::Source,
                    "Stream/Input/Audio" => NodeKind::StreamInput,
                    "Stream/Output/Audio" => NodeKind::StreamOutput,
                    _ => NodeKind::Unknown(value.into()),
                };
            }
            "device.id" => {
                node_info.device_id = value.parse::<u32>().map_or_else(
                    |e| {
                        println!("Error while parsing Node info property 'device.id' {e}");
                        None
                    },
                    Some,
                )
            }
            _ => {}
        }
        node_info.props.insert(key.into(), value.into());
    }
    Ok(node_info)
}
