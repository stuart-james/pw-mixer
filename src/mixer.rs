use std::{collections::{HashMap, hash_map::Entry}, ops::Deref};
use libspa::{
  param::ParamType, pod::{self, serialize::PodSerializer}, sys
};
use pipewire::node::Node;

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
pub struct MixerState {
    pub id: u32,
    pub volume_target: VolumeTarget,
    pub volume: VolumeProps,
}

impl std::fmt::Display for MixerState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, " ID: {}", self.id)?;
        write!(f, "\n Volume:\n{}", self.volume)?;
        write!(f, "\n Volume Target: {:?}", self.volume_target)?;

        Ok(())
    }
}

pub struct Mixer {
    pub cache: HashMap<u32, MixerState>,
    pub default_sink: Option<u32>,
    pub default_source: Option<u32>,
}

impl Mixer {
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
            default_sink:None,
            default_source:None,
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
    pub fn handle_metadata(&mut self, id: u32, objects: &ObjectManager) -> (Option<event::MixerEvent>, Option<event::MixerEvent>) {
      let metadata = objects.get_medatadata(&id).expect("Metadata to be registered");
      let mut changed = (None, None);
      if let Some(default_source) = &metadata.default_source {
        let id = objects.list_nodes().iter().find_map(|node| 
          node.info.as_ref()
          .and_then(|info| info.name.as_deref())
          .is_some_and(|name| name == default_source.deref())
          .then_some(node.proxy_id)
        );
        if self.default_source != id {
          self.default_source = id;
          changed.0.replace( event::MixerEvent::DefaultSourceChanged(event::DefaultSourceChanged(self.default_source)));
        }      
      }
      if let Some(default_sink) = &metadata.default_sink {
        let id = objects.list_nodes().iter().find_map(|node| 
          node.info.as_ref()
          .and_then(|info| info.name.as_deref())
          .is_some_and(|name| name == default_sink.deref())
          .then_some(node.proxy_id)
        );
        if  self.default_sink != id {
          self.default_sink = id;
          changed.1.replace(event::MixerEvent::DefaultSinkChanged(event::DefaultSinkChanged(self.default_source)));
        }
      }
      changed 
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
                let (device, entry) = objects.get_device_with_global_id(&device_id).ok_or(AppError{
                  kind: ErrorKind::MixerDeviceNotFound,
                  message: format!("Device for Node ({}) is not regesterd in OM", node_entry.1.proxy_id),
                  source: None,
                })?;
                let route = entry
                        .routes
                        .get(&route_device)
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
                println!("Setting node param");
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
          && state.volume.mute.is_some(){
            volume_props.mute = mute 
        }
        if let Some(next_vol) = vol { 
          if state.volume.volume.is_some(){
           volume_props.volume = vol;
          } 
          if let Some(curr_channel_vols) = &state.volume.channel_volumes {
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
          && route_entry.volume.as_ref().is_some_and(|vol| vol != &state.volume) 
        {
          state.volume = route_entry.volume.as_ref().cloned().unwrap_or_default();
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
    ) -> Result<&MixerState, AppError> {

        let node = objects.get_node(&node_id).ok_or(AppError::new(
            ErrorKind::MixerNodeNotFound, 
            format!("Could not update mixer state. Node ({node_id}) not registered in ObjectManager"), 
            None )
          )?.1;

        let volume_target = Self::resolve_node_target( node);
        match self.cache.entry(node.proxy_id) {
          Entry::Occupied(entry) =>{
            let state = entry.into_mut();
            if volume_target != state.volume_target {
              state.volume_target = volume_target;
            }            
            Ok(state)
          }
          Entry::Vacant(entry) => {
            let state = entry.insert(MixerState { id: node_id, volume_target, volume: node.volume.as_ref().cloned().unwrap_or_default()});
            Ok(state)
          }
        }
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
          if &state.volume != new_volume {
            state.volume = new_volume.clone();
            Ok(Some(state) )
          }else {
            Ok(None)
          }
        }
        Entry::Vacant(entry) => {
          let volume_target = Self::resolve_node_target(node);
          let volume = Self::get_node_volume(&volume_target, node, objects) ;
          let state = entry.insert(
              MixerState { id: node.proxy_id, volume_target, volume}
            );
          Ok(Some(state))
        }
      }
    }
    pub fn get_volume_props(&self, node_id: u32) -> Option<VolumeProps> { 
      Some(self.cache.get(&node_id)?.volume.clone())
    }
    pub fn get_volume(&self, node_id: u32) -> Option<(f32, bool)> {
      let state = self.cache.get(&node_id)?;
      let vol = state.volume
        .channel_volumes
        .as_ref()
        .and_then(|vols| vols.first())
        .cloned()
        .or(state.volume.volume)?;

      Some((vol.cbrt(), state.volume.mute.unwrap_or(false)))
    }
}
