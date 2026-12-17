
use std::{cell::Cell, collections::HashMap,  fmt::Display, num::ParseIntError, rc::Rc, sync::Arc};
use libspa::{
    param::ParamType,
    pod::{self, Value, deserialize::PodDeserializer},
    utils::dict::DictRef,
};
use pipewire::{ channel::Sender, node::Node, proxy::Listener};

use crate::pw_backend::volume::VolumeProps;


type ParamSeq = i32;

#[allow(unused)]
#[derive(Debug)]

pub enum NodeEventMsg {
    Param(NodeProps, ParamSeq),
    Info(NodeInfo),
    //SetParam(NodeProps),
    Volume(VolumeProps),
}


#[derive(Debug, Clone, Copy)]
pub struct NodeProps {
    pub volume: Option<f32>,
    pub channel_volume: Option<(f32, f32)>,
    pub muted: Option<bool>,
}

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
    pub card_profile_device: Option<u32>,
    pub application_name: Option<Arc<str>>,
}
impl Display for NodeInfo{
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


#[derive(Debug, Clone)]
pub struct NodeEntryState {
    pub info: Option<NodeInfo>,
    pub volume: Option<VolumeProps>,
}

// TODO we need to store additional data about the nodes
// related objects - Route (device)

#[allow(unused)]
#[derive(Debug)]
pub struct NodeEntry {
    pub proxy: Node,
    //pub state: NodeEntryState,
    pub global_id: u32,
    pub info: Option<NodeInfo>,
    pub volume: Option<VolumeProps>,
    pub observed: Rc<Cell<bool>>,
}

#[allow(unused)]
pub enum NodeChangeEvent {
    PropsChanged(VolumeProps),
    InfoChanged(NodeInfo),
}
impl NodeEntry {
    pub fn state(&self) -> NodeEntryState {
        NodeEntryState {
            info: self.info.clone(),
            volume: self.volume.clone(),
        }
    }
    pub fn new(proxy: Node, global_id: u32) -> Self {
        Self {
            info: None,
            volume: None,
            observed: Rc::new(Cell::new(false)),
            proxy,
            global_id,
        }
    }
    pub fn handle_event(&mut self, msg: NodeEventMsg) -> Option<NodeChangeEvent> {
        match msg {
            //NodeEventMsg::SetParam(props) => {
            //    let obj = build_param_pod(props);
            //    dbg!(&obj);
            //    let values = pw::spa::pod::serialize::PodSerializer::serialize(
            //        std::io::Cursor::new(Vec::new()),
            //        &pw::spa::pod::Value::Object(obj),
            //    )
            //    .unwrap()
            //    .0
            //    .into_inner();

            //    self.proxy.set_param(
            //        ParamType::Props,
            //        0,
            //        pw::spa::pod::Pod::from_bytes(&values).unwrap(),
            //    );
            //    None
            //}
            NodeEventMsg::Param(_props, _) => {
                //if let Some(curr_props) = &mut self.state.props {
                //    let mut changed = false;
                //    if let Some(muted) = props.muted
                //        && curr_props
                //            .muted
                //            .is_none_or(|curr_muted| muted != curr_muted)
                //    {
                //        curr_props.muted = Some(muted);
                //        changed = true;
                //    };
                //    if let Some(vols) = props.channel_volume
                //        && curr_props
                //            .channel_volume
                //            .is_none_or(|curr_vols| curr_vols.0 != vols.0 && curr_vols.1 != vols.1)
                //    {
                //        curr_props.channel_volume = Some(vols);
                //        changed = true;
                //    };
                //    if let Some(vol) = props.volume
                //        && curr_props.volume.is_none_or(|curr_vol| vol != curr_vol)
                //    {
                //        curr_props.volume = Some(vol);
                //        changed = true;
                //    }
                //    if changed {
                //        Some(NodeChangeEvent::PropsChanged(*curr_props))
                //    } else {
                //        None
                //    }
                //} else {
                //    self.state.props = Some(props);
                //    Some(NodeChangeEvent::PropsChanged(props))
                //}
                None
            }
            NodeEventMsg::Info(info) => {
                self.info = Some(info.clone());
                Some(NodeChangeEvent::InfoChanged(info))
            }
            NodeEventMsg::Volume(props) => {
                self.volume = Some(props.clone());
                Some(NodeChangeEvent::PropsChanged(props))
            }
        }
    }
    pub fn attach_listener(&self, id: u32, sender: Sender<MsgToBackend>) -> Box<dyn Listener> {
        let param_sender = sender.clone();
        //let observed = self.observed.clone();

        let listener = self
            .proxy
            .add_listener_local()
            .info(move |_info| {
              if let Some(props) = _info.props(){
                  match process_node_info(_info.id(), props) {
                  Ok(info) => {_ = sender.send(MsgToBackend::_NodeEvent(id, NodeEventMsg::Info(info)))},
                  Err(err) => eprintln!("{err:?}"),
                 
                };
              }
            })
            .param(move |_seq, _type_id, _index, _next, param| {
                if ParamType::Props == _type_id
                    && let Some(param) = param
                {
                    let Ok((_, val)) =
                        PodDeserializer::deserialize_from::<pod::Value>(param.as_bytes())
                    else {
                        println!("error parsing node param pod");
                        return;
                    };
                    if let Value::Object(obj) = val {
                        let _ = param_sender.send(MsgToBackend::_NodeEvent(
                            id,
                            NodeEventMsg::Volume(VolumeProps::from_pod_object(&obj)),
                        ));
                    } else {
                        eprintln!("Unexpected node param pod value type. Expected ValueObject for Node ParamProps (2)");
                    }
                }
            })
            .register();

        self.proxy.subscribe_params(&[ParamType::Props]);
        Box::new(listener)
    }
}

fn process_node_info(
    id: u32,
    info_props: &DictRef,
) -> Result<NodeInfo, AppError> {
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
              let route_id: Result<u32, ParseIntError> = value
                .parse();
              node_info.card_profile_device = Some(
                route_id.map_err(|e| AppError::new(ErrorKind::NodeInfoError, "Unable to parse card.profile.device value into u32".into(), Some(Box::new(e))) )?
              );
            },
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

//fn process_node_param(
//    id: ParamType,
//    param: Option<&Pod>,
//    observed: bool,
//) -> Option<(NodeProps, Object)> {
//    if id != pw::spa::param::ParamType::Props {
//        return None;
//    }
//
//    let obj = match pw::spa::pod::deserialize::PodDeserializer::deserialize_from::<pod::Value>(
//        param?.as_bytes(),
//    ) {
//        Ok((_, libspa::pod::Value::Object(v))) => v,
//        Ok(_) => return None,
//        Err(e) => {
//            eprintln!("Error deserializing pod {:?}", e);
//            return None;
//        }
//    };
//    let mut props = NodeProps {
//        volume: None,
//        channel_volume: None,
//        muted: None,
//    };
//
//    for prop in obj.properties.iter() {
//        if prop.key == libspa::sys::SPA_PROP_channelVolumes
//            && let pod::Value::ValueArray(pod::ValueArray::Float(v)) = &prop.value
//            && let Some(left) = v.first()
//            && let Some(right) = v.get(1)
//        {
//            if observed {
//                dbg!(prop);
//            }
//            props.channel_volume = Some((*left, *right));
//        }
//
//        if prop.key == libspa::sys::SPA_PROP_volume
//            && let pod::Value::Float(vol) = prop.value
//        {
//            if observed {
//                dbg!(prop);
//            }
//            props.volume = Some(vol)
//        }
//        if prop.key == libspa::sys::SPA_PROP_mute
//            && let pod::Value::Bool(muted) = prop.value
//        {
//            if observed {
//                dbg!(prop);
//            }
//            props.muted = Some(muted)
//        }
//    }
//    //if props.channel_volume.is_some() {
//    //  dbg!(&obj);
//    //}
//    Some((props, obj))
//}
//
