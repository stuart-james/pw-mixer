use libspa::{self, param::ParamType, pod::deserialize::PodDeserializer};
use pipewire::{
    channel::Sender,
    device::{Device, DeviceInfoRef},
    proxy::Listener,
    spa::pod::{Pod, Value},
};
use std::{
    fmt::{Debug, Display},
    sync::Arc,
};

use super::{
    event::{PwBackendEvent, PwObjectEvent},
    volume::VolumeProps,
};

#[derive(Debug, Clone)]
pub enum DeviceEventMsg {
    InfoChanged(DeviceEntryInfo),
    RoutePropsChanged(DeviceRouteProps),
}

pub fn add_device_listener(
    proxy_id: u32,
    device: &Device,
    sender: Sender<PwBackendEvent>,
) -> Box<dyn Listener> {
    let sender_clone = sender.clone();
    let listener = device.add_listener_local().info(move |info| {
        let id = info.id();
        if let Some(props) = get_updated_info(info) {
            let _ = sender_clone.send(PwBackendEvent::Object(PwObjectEvent::DeviceInfo {
                proxy_id,
                info: props,
            }));
        }
    });

    let listener = listener
        .param(move |_seq, type_id, _, _, param| {
            if ParamType::Route == type_id
                && let Some(props) = get_updated_route_params(param)
            {
                let _ = sender.send(PwBackendEvent::Object(PwObjectEvent::DeviceRoute {
                    proxy_id,
                    props,
                }));
            };
        })
        .register();

    device.subscribe_params(&[ParamType::Route]);
    Box::new(listener)
}
pub fn get_updated_info(new_info: &DeviceInfoRef) -> Option<DeviceEntryInfo> {
    let props_iter = new_info.props()?.iter();
    let mut info = DeviceEntryInfo {
        id: new_info.id(),
        description: None,
        name: None,
        media_class: None,
    };
    for (k, v) in props_iter {
        match k {
            "device.description" => info.description = Some(v.into()),
            "media.class" => info.media_class = Some(v.into()),
            "device.name" => info.name = Some(v.into()),
            _ => {}
        }
    }
    Some(info)
}

pub fn get_updated_route_params(param: Option<&Pod>) -> Option<DeviceRouteProps> {
    let obj = match PodDeserializer::deserialize_from::<Value>(param?.as_bytes()) {
        Ok((_, libspa::pod::Value::Object(v))) => Some(v),
        Ok(_) => None,
        Err(_) => {
            eprint!("Error deserializing pod");
            return None;
        }
    }?;

    let mut out = DeviceRouteProps {
        index: None,
        direction: None,
        volume: None,
        name: None,
    };
    for prop in obj.properties.iter() {
        if libspa::sys::SPA_PARAM_ROUTE_direction == prop.key {
            if let Value::Id(v) = prop.value
                && v.0 == libspa::sys::SPA_DIRECTION_INPUT
            {
                out.direction = Some(RouteDirection::Input);
            } else if let Value::Id(v) = prop.value
                && v.0 == libspa::sys::SPA_DIRECTION_OUTPUT
            {
                out.direction = Some(RouteDirection::Output);
            } else {
                warn_bad_val(
                    "0_u32 (Input) or 1_u32 (Output)",
                    "SPA_PARAM_ROUTE_direction",
                    &prop.value,
                );
            }
        } else if libspa::sys::SPA_PARAM_ROUTE_index == prop.key {
            if let Value::Int(v) = prop.value {
                out.index = Some(v);
            } else {
                warn_bad_val("Int", "SPA_PARAM_ROUTE_index", &prop.value);
            }
        } else if libspa::sys::SPA_PARAM_ROUTE_name == prop.key {
            if let Value::String(v) = &prop.value {
                out.name = Some(v.as_str().into());
            } else {
                warn_bad_val("String", "SPA_PARAM_ROUTE_name", &prop.value);
            }
        } else if libspa::sys::SPA_PARAM_ROUTE_props == prop.key {
            if let Value::Object(obj) = &prop.value {
                out.volume = Some(VolumeProps::from_pod_object(obj));
            } else {
                warn_bad_val("Object", "SPA_PARAM_ROUTE_props", &prop.value);
            };
        }
    }
    Some(out)
}

fn warn_bad_val(exp: &str, param: &str, recv: &Value) {
    eprintln!("Expected {} for {} but recieved {:#?}", exp, param, recv)
}

#[derive(Debug, Clone)]
pub struct DeviceEntryInfo {
    pub id: u32,
    pub description: Option<Arc<str>>,
    pub name: Option<Arc<str>>,
    pub media_class: Option<Arc<str>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RouteDirection {
    Input,
    Output,
}
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceRouteProps {
    pub index: Option<i32>,
    pub direction: Option<RouteDirection>,
    pub volume: Option<VolumeProps>,
    pub name: Option<Arc<str>>,
}

impl Display for DeviceRouteProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self.name.as_deref().unwrap_or("Unknown name");
        writeln!(f, "Route Props")?;
        writeln!(f, "Direction: {:?}", self.direction)?;
        writeln!(f, "Name: {name}")?;
        if let Some(volume) = &self.volume {
            write!(f, "{volume}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct DeviceEntryState {
    pub route: Option<DeviceRouteProps>,
    pub info: Arc<DeviceEntryInfo>,
}
