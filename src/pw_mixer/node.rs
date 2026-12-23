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
impl NodeKind {
    pub fn from_str(s: &str) -> Self {
        match s {
            "Audio/Sink" => Self::Sink,
            "Audio/Source" => Self::Source,
            "Stream/Input/Audio" => Self::StreamInput,
            "Stream/Output/Audio" => Self::StreamOutput,
            _ => Self::Unknown(s.into()),
        }
    }
}
#[allow(unused)]
#[derive(Debug, Clone)]
pub struct NodeInfo {
    pub id: u32,
    pub kind: NodeKind,
    pub name: Option<Arc<str>>,
    pub device_id: Option<u32>,
    pub description: Option<Arc<str>>,
    pub card_profile_device: Option<i32>,
    pub application_name: Option<Arc<str>>,
    pub application_process_id: Option<Arc<str>>,
    pub media_category: Option<Arc<str>>,
    pub media_class: Option<Arc<str>>,
    pub media_type: Option<Arc<str>>,
    pub media_icon: Option<Arc<str>>,
    pub target_object: Option<Arc<str>>,
    pub node_target: Option<Arc<str>>,
    pub node_nick: Option<Arc<str>>,
}

impl NodeInfo {
    fn from_props(id: u32, info_props: &DictRef) -> Result<Self, AppError> {
        let mut node_info = Self {
            id,
            kind: NodeKind::None,
            name: None,
            device_id: None,
            description: None,
            card_profile_device: None,
            application_name: None,
            application_process_id: None,
            media_category: None,
            media_class: None,
            media_type: None,
            media_icon: None,
            node_target: None,
            node_nick: None,
            target_object: None,
        };

        for (key, value) in info_props.iter() {
            match key {
                "node.name" => node_info.name = Some(value.into()),
                "card.profile.device" => {
                    let route_id: Result<i32, ParseIntError> = value.parse();
                    node_info.card_profile_device = Some(route_id.map_err(|e| {
                        AppError::new(
                            ErrorKind::NodeInfo,
                            "Unable to parse card.profile.device value into u32".into(),
                            Some(Box::new(e)),
                        )
                    })?);
                }
                "node.description" => node_info.description = Some(value.into()),
                "application.name" => node_info.application_name = Some(value.into()),
                "applicatoin.process.id" => node_info.application_process_id = Some(value.into()),
                "media.category" => node_info.media_class = Some(value.into()),
                "media.type" => node_info.media_type = Some(value.into()),
                "media.class" => {
                    node_info.kind = NodeKind::from_str(value);
                    node_info.media_class = Some(value.into());
                }
                "media.icon" => node_info.media_icon = Some(value.into()),
                "node.target" => node_info.node_target = Some(value.into()),
                "node.nick" => node_info.node_nick = Some(value.into()),
                "target.object" => node_info.target_object = Some(value.into()),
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
        }
        //println!();
        Ok(node_info)
    }
}

impl std::fmt::Display for NodeInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self.name.as_deref().unwrap_or("Unknown Name");
        write!(f, " ID: {}", self.id)?;
        if let Some(id) = &self.device_id {
            write!(f, "\n device_id: {id}")?;
        }
        if let Some(id) = &self.card_profile_device {
            write!(f, "\n card_profile_device: {id}")?;
        }
        let props = [
            (&self.node_nick, "node_nick"),
            (&self.description, "description"),
            (&self.application_name, "application_name"),
            (&self.application_process_id, "application_process_id"),
            (&self.media_category, "media_category"),
            (&self.media_class, "media_class"),
            (&self.media_type, "media_type"),
            (&self.media_icon, "media_icon"),
            (&self.target_object, "target_object"),
            (&self.media_type, "media_type"),
            (&self.node_target, "node_target"),
        ];
        for (value, prop) in props.iter() {
            if let Some(value) = value {
                write!(f, "\n {prop}: {value}")?;
            }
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
        if let Some(info_props) = info.props()
            && !info_props.is_empty()
            && let Ok(info) = NodeInfo::from_props(info.id(), info_props)
        {
            let _ = sender_clone.send(PwBackendEvent::Object(PwObjectEvent::NodeInfo {
                proxy_id,
                info,
            }));
        }
        //let msg = match  {
        //    Ok(info) => PwObjectEvent::NodeInfo { proxy_id, info },
        //    Err(e) => PwObjectEvent::Error(e),
        //};
        //let _ = sender_clone.send(PwBackendEvent::Object(msg));
    });
    let sender_clone = sender.clone();
    let listener = reg
        .param(move |_seq, param_type, _, _, param| {
            if ParamType::Props != param_type {
                return;
            }
            if let Some(param) = param {
                match PodDeserializer::deserialize_from::<Value>(param.as_bytes()).map_err(|_| {
                    AppError::new(
                        ErrorKind::DeserializeParam,
                        "unable to deserializing pod object".into(),
                        None,
                    )
                }) {
                    Ok((_, Value::Object(obj))) => {
                        let props = VolumeProps::from_pod_object(&obj);
                        if props.is_not_empty() {
                            let msg = PwObjectEvent::NodeParam { proxy_id, props };
                            _ = sender_clone.send(PwBackendEvent::Object(msg));
                        }
                    }
                    Err(e) => eprintln!("{}", e),
                    _ => (),
                };
            }
        })
        .register();

    Box::new(listener)
}
