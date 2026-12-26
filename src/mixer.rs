use std::{collections::{HashMap, hash_map::Entry}, ops::Deref, sync::Arc};
use libspa::{
  param::ParamType, pod::{self, serialize::PodSerializer}, sys
};
use pipewire::{metadata, node::Node};

use crate::object_manager::MetadataEntry;

use super::{
  VolumeProps,
  object_manager::{ObjectManager, NodeEntry},
  error::{AppError, ErrorKind},
  event
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VolumeTarget {
    Node { node_id: u32 },
    Route { device_id: u32, route_device: i32},
}

#[derive(Debug, Clone)]
pub enum NodeProperties {
  Source{is_default: bool},
  Sink{is_default: bool},
  Stream,
}


impl NodeProperties {
  pub fn from_str(media_class: &str) -> Option<Self>{
    Self::from_str_with_default(media_class, false)
  } 
  pub fn from_str_with_default(media_class: &str, is_default: bool) -> Option<Self>{
    match media_class{
      "Audio/Source" => Some(Self::Source{is_default}),
      "Audio/Sink" => Some(Self::Sink{is_default}),
      "Audio/Stream" => Some(Self::Stream),
      _ => None
    }

  }
  pub fn as_updated_default (&self, is_default: bool) -> Self{
    match self {
      Self::Source { is_default: _ } => Self::Source { is_default },
      Self::Sink{ is_default: _ } => Self::Sink{ is_default },
      Self::Stream => Self::Stream, 
    } 
  }
}


#[derive(Debug, Clone)]
pub struct MixerState {
    pub id: u32,
    pub volume_target: VolumeTarget,
    pub props: VolumeProps,
    pub volume: Option<f32>, 
    pub node_props: NodeProperties
}

impl std::fmt::Display for MixerState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, " ID: {}", self.id)?;
        if let Some(vol) = self.volume{
          write!(f, "\n Volume: {:.2}", vol)?;
        }
        write!(f, "\n Props:\n{}", self.props)?;
        write!(f, "\n Volume Target: {:?}", self.volume_target)?;

        Ok(())
    }
}


#[derive(Debug, Default)]
pub struct MixerMetadata {
  default_source_name: Option<Arc<str>>,
  default_sink_name: Option<Arc<str>>,
  default_sink_id: Option<u32>,
  default_source_id: Option<u32>,
}

#[derive(Default, Debug)]
struct NodeDefaultChange {
  source: (bool, Option<u32>),
  sink: (bool, Option<u32>),
} 

impl MixerMetadata {
  fn new() -> Self {
    Self::default()
  }
  /// Returns true if node is default and metadata was updated  
  fn update_if_default_sink(&mut self, node: &NodeEntry) -> bool {
    if self.default_sink_id.is_some() {
      false
    }else if let Some(node_name) = node.info.as_ref().and_then(|info| info.name.as_ref())
      && self.default_sink_name.as_ref().is_some_and(|name| name == node_name) {
      self.default_sink_id.replace(node.proxy_id);
      true
    }else {
      false
    }
  }
  /// Returns true if node is default and metadata was updated or if is the default 
  fn update_if_default_source(&mut self, node: &NodeEntry) -> bool {
    if self.default_source_id.is_some(){
      false 
    }else if let Some(node_name) = node.info.as_ref().and_then(|info| info.name.as_ref())
      && self.default_source_name.as_ref().is_some_and(|name| name == node_name) {
      self.default_source_id.replace(node.proxy_id);
      true
    }else {
      false
    }
  }
  fn update_default(&mut self, metadata: &MetadataEntry) -> NodeDefaultChange {
   let source = {
     if metadata.default_source != self.default_source_name{
        println!("changed source");
        self.default_source_name = metadata.default_source.clone();
        let prev_id = self.default_source_id;
        self.default_source_id = None;
        (true, prev_id)
    } else { (false, None )}
    };
  
    let sink = {
      if metadata.default_sink != self.default_sink_name {
        self.default_sink_name = metadata.default_sink.clone();
        let prev_id = self.default_source_id;
        self.default_sink_id = None;
        (true, prev_id) 
      }else { (false, None) }
    };
    NodeDefaultChange{source,sink}
  }
  fn is_default_source(&self, id: u32) -> bool {
    self.default_source_id.is_some_and(|default_id| id == default_id)
  }
  fn is_default_sink(&self, id: u32) -> bool {
    self.default_sink_id.is_some_and(|default_id| id == default_id)
  }
}

pub struct Mixer {
    pub cache: HashMap<u32, MixerState>,
    metadata: MixerMetadata,
}

impl Mixer {
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
            metadata: MixerMetadata::new(),
        }
    }
    pub fn resolve_node_target(node_entry: &NodeEntry) -> VolumeTarget {
        if let Some(info) = &node_entry.info
            && let Some(device_id) = info.device_id
            && let Some(route_device) = info.card_profile_device
        {
            VolumeTarget::Route {
                device_id,
                route_device,
            }
        } else {
            VolumeTarget::Node { node_id: node_entry.proxy_id}
        }
    }
    pub fn handle_metadata(&mut self, id: u32, objects: &ObjectManager) -> (bool, bool){
      let metadata = objects.get_medatadata(&id).expect("Metadata to be registered");
      let mut required_changes = self.metadata.update_default(metadata);
      let sink_changed = required_changes.sink.0;
      let source_changed = required_changes.source.0;
      if required_changes.source.0 || required_changes.sink.0  {
        for state in self.cache.values_mut() {
          if !required_changes.source.0 && required_changes.source.1.is_none() && 
            !required_changes.sink.0 && required_changes.sink.1.is_none() {
              break;
          }
          let Some((_, node_entry)) = objects.get_node(&state.id) else {
            eprintln!("Mixer Sate entry ({}) does not exist in OM", state.id);
            continue
          };
          if required_changes.source.0{
            required_changes.source.0 = !self.metadata.update_if_default_sink(node_entry);
            state.node_props = state.node_props.as_updated_default(false)
          }
          if required_changes.source.0 {
            required_changes.source.0 = !self.metadata.update_if_default_source(node_entry);
          }
          if let Some(prev_source_id) = required_changes.source.1 &&
          node_entry.proxy_id == prev_source_id {
            state.node_props = state.node_props.as_updated_default(false);
            required_changes.source.1 = None
          }
          if let Some(prev_sink_id) = required_changes.sink.1 &&
          node_entry.proxy_id == prev_sink_id{
            state.node_props = state.node_props.as_updated_default(false);
            required_changes.sink.1 = None
          }
        }
      } else {
        println!("No changes")
      }

      (sink_changed, source_changed)
    }
    pub fn set_volume_target_param(
      target: &VolumeTarget,
      volume: &VolumeProps,
      node_entry: (&Node, &NodeEntry),
      objects: &ObjectManager,  
    ) -> Result<(), AppError>{
        match target{
            VolumeTarget::Node { node_id: _ } => {
                let object = libspa::pod::Object {
                    type_: sys::SPA_TYPE_OBJECT_Props,
                    id: ParamType::Props.as_raw(),
                    properties: volume.to_pod_props(),
                };

                let bytes = PodSerializer::serialize(
                    std::io::Cursor::new(Vec::new()),
                    &pod::Value::Object(object),
                )
                .map(|(bytes, _)| bytes.into_inner())
                .map_err(|e| {
                    AppError::new(
                        ErrorKind::PodSerialization,
                        format!("unable to serialize object {}", e),
                        None,
                    )
                })?;
                let pod = pod::Pod::from_bytes(&bytes).ok_or(AppError {
                    kind: ErrorKind::PodSerialization,
                    message: "empty pod".to_string(),
                    source: None,
                })?;
                node_entry.0.set_param(ParamType::Props, 0, pod);
                Ok(())
            }
            VolumeTarget::Route {
                device_id,
                route_device,
            } => {
                let (device, entry) = objects.get_device_with_global_id(device_id).ok_or(AppError{
                  kind: ErrorKind::MixerDeviceNotFound,
                  message: format!("Device for Node ({}) is not regesterd in OM", node_entry.1.proxy_id),
                  source: None,
                })?;
                let route = entry
                        .routes
                        .get(route_device)
                        .ok_or(AppError{
                  kind: ErrorKind::MixerDeviceNotFound,
                  message: format!("Device Route wtih ID {} for Node ({}) is not regesterd in OM", route_device, node_entry.1.proxy_id),
                  source: None,
                })?;
                let merged_volume = route.volume.as_ref().map(|curr_vol| {
                      curr_vol.to_merged(volume) 
                    }).unwrap_or(volume.clone());
                                    
                let _ = route.index.ok_or(
                      AppError::new(
                        ErrorKind::SetVolume, 
                        format!("Cannot set volume for Node ({}) Device ({}) route. Expected route index property on param Route", node_entry.1.proxy_id, device_id), None)
                      )?;

                let mut route_to_send = route.clone();
                route_to_send.volume.replace(merged_volume);

                let route_pod = route_to_send.into_pod();
                let bytes = PodSerializer::serialize(
                    std::io::Cursor::new(Vec::new()),
                    &pod::Value::Object(route_pod),
                )
                .map(|(bytes, _)| bytes.into_inner())
                .map_err(|e| {
                    AppError::new(
                        ErrorKind::PodSerialization,
                        format!("unable to serialize object {}", e),
                        None,
                    )
                })?;

                let param = pod::Pod::from_bytes(&bytes).ok_or(AppError {
                    kind: ErrorKind::PodSerialization,
                    message: "empty pod".to_string(),
                    source: None,
                })?;
                device.set_param(libspa::param::ParamType::Route, 0, param);
                Ok(())
            }
        }
    }
    pub fn set_volume_props(
        &self,
        id: u32,
        vol: VolumeProps,
        objects: &ObjectManager,
    ) -> Result<(), AppError> {
        let entry = objects.get_node(&id).ok_or(AppError::new(
            ErrorKind::MixerNodeNotFound,
            format!("Node ({id}) not found while setting volume"),
            None,
        ))?;
        let state = self.cache.get(&id).ok_or(AppError{
          kind: ErrorKind::MixerNodeNotFound,
          message: format!("Mixer node not found with ID {id}"),
          source: None
        })?;
        Self::set_volume_target_param(&state.volume_target, &vol, entry, objects)
    }
    pub fn set_volume(
        &self,
        id: u32,
        vol: Option<f32>,
        mute: Option<bool>,
        objects: &ObjectManager,
    ) -> Result<(), AppError>{
        let entry = objects.get_node(&id).ok_or(AppError::new(
            ErrorKind::MixerNodeNotFound,
            format!("Node ({id}) not found while setting volume"),
            None,
        ))?;

        let state = self.cache.get(&id).ok_or(AppError{
          kind: ErrorKind::MixerNodeNotFound,
          message: format!("Mixer node not found with ID {id}"),
          source: None
        })?;

        let mut volume_props = VolumeProps::new(); 
        if mute.is_some() 
          && state.props.mute.is_some(){
            volume_props.mute = mute 
        }
        if let Some(next_vol) = vol { 
          if state.props.volume.is_some(){
           volume_props.volume = vol;
          } 
          if let Some(curr_channel_vols) = &state.props.channel_volumes {
            volume_props.channel_volumes.replace(
              curr_channel_vols.iter().map(|_| next_vol).collect()
              );
          }
        }
        Self::set_volume_target_param(&state.volume_target, &volume_props, entry, objects)
    }
    pub fn reconcile_device_node_state(&mut self, device_id: &u32, route_device: &i32, objects: &ObjectManager) -> impl Iterator<Item = &MixerState> {
      let route_entry = objects.get_device(device_id)
        .expect("Device to be registered in OM")
        .routes
        .get(route_device)
        .expect("Route to exist");
         
      self.cache.values_mut().filter_map(move |state| {
        if let VolumeTarget::Route { device_id: item_device_id, route_device: item_route_device } = state.volume_target && 
          device_id == &item_device_id && route_device == &item_route_device
          && route_entry.volume.as_ref().is_some_and(|vol| vol != &state.props) 
        {
          state.props = route_entry.volume.as_ref().cloned().unwrap_or_default();
          Some(&*state)
        }else {
          None
        }
       })
    }
    pub fn on_node_info_changed(
        &mut self,
        node_id: u32,
        objects: &ObjectManager,
    ) -> Result<Option<(&MixerState, bool)>, AppError> {
        let node = objects.get_node(&node_id).ok_or(AppError::new(
            ErrorKind::MixerNodeNotFound, 
            format!("Could not update mixer state. Node ({node_id}) not registered in ObjectManager"), 
            None )
          )?.1;

        let volume_target = Self::resolve_node_target( node);

        let is_updated_default = self.metadata.update_if_default_sink(node) || self.metadata.update_if_default_sink(node);

        let out = match self.cache.entry(node.proxy_id) {
          Entry::Occupied(entry) =>{
            let state = entry.into_mut();
            if is_updated_default{
              state.node_props = state.node_props.as_updated_default(true);
            }
            if volume_target != state.volume_target {
              state.volume_target = volume_target;
            }            
            Some((&*state, false))
          }
          Entry::Vacant(entry) => {
            node.info
              .as_ref()
              .and_then(|info| info.media_class.as_deref())
              .and_then(|mc| NodeProperties::from_str_with_default(
                  mc, 
                  self.metadata.is_default_sink(node.proxy_id) || self.metadata.is_default_source(node.proxy_id) )
                )
              .map(|kind| MixerState { 
                id: node_id, 
                volume_target, 
                props: node.volume.as_ref().cloned().unwrap_or_default(), 
                volume: node.volume.as_ref().and_then(|vol| vol.linear_volume()),
                node_props: kind
              })
              .map(|state| (&*entry.insert(state), true))
          }
        };
        Ok(out)
    }
    pub fn get_node_volume(target: &VolumeTarget, node: &NodeEntry,objects: &ObjectManager) -> VolumeProps{
      match target {
        VolumeTarget::Node{node_id: _} =>{
          node.volume.as_ref().cloned().unwrap_or_default()
        }
        VolumeTarget::Route { device_id, route_device } => {
          if let Some(route) = objects.get_device(device_id)
            .and_then(|dev| dev.routes.get(route_device)){
            route.volume.as_ref().cloned().unwrap_or_default()
          } else {
            VolumeProps::new()
          }
        }
      }
    }
    pub fn on_node_param_changed(&mut self, node_id: u32, objects: &ObjectManager) -> Result<Option<&MixerState>, AppError> {
      let node = objects.get_node(&node_id)
        .ok_or(AppError::new(ErrorKind::MixerNodeNotFound, format!("Could not update mixer state. Node ({node_id}) not registered in ObjectManager"), None ))?
        .1;
      let new_volume = node.volume.as_ref().ok_or( 
        AppError {
          kind: ErrorKind::MixerNodeInvalid,
          message: format!("Node ({node_id}) has no volume field"),
          source: None
        }
      )?;
      

      match self.cache.entry(node.proxy_id) {
        Entry::Occupied(entry) => {
          let state = entry.into_mut(); 
          if &state.props != new_volume {
            state.props = new_volume.clone();
            state.volume = new_volume.linear_volume();
            Ok(Some(state) )
          }else {
            Ok(None)
          }
        }
        Entry::Vacant(entry) => {
          let volume_target = Self::resolve_node_target(node);
          let props = Self::get_node_volume(&volume_target, node, objects) ;

          let is_default = self.metadata.update_if_default_sink(node) 
            || self.metadata.update_if_default_source(node) 
            || self.metadata.is_default_sink(node.proxy_id) 
            || self.metadata.is_default_sink(node.proxy_id);

          Ok(node.info
              .as_ref()
              .and_then(|info| info.media_class.as_deref())
              .and_then(|mc| NodeProperties::from_str_with_default(mc, is_default))
              .map(|kind| MixerState { 
                id: node_id, 
                volume_target, 
                props,
                volume: node.volume.as_ref().and_then(|vol| vol.linear_volume()),
                node_props: kind 
              })
              .map(|state| &*entry.insert(state))
          )
        }
      }
    }
    pub fn get_volume_state(&self, node_id: u32) -> Option<&MixerState> {
      self.cache.get(&node_id)
    }
    pub fn get_volume(&self, node_id: u32) -> Option<(f32, bool)> {
      let state = self.cache.get(&node_id)?;
      Some((state.volume?, state.props.mute?))
    }
}

