use libspa::{
    self,
    param::ParamType,
    pod::{self, deserialize::PodDeserializer, property},
    sys,
};
use pipewire::{
    channel::Sender,
    device::{Device, DeviceChangeMask, DeviceInfoRef},
    proxy::Listener,
    spa::pod::{Pod, Value},
};
use std::{
    fmt::{Debug, Display},
    sync::Arc,
};

use super::{
    event::{PwBackendEvent, PwObjectEvent},
    pod::SpaProp,
    volume::VolumeProps,
};

pub fn add_device_listener(
    proxy_id: u32,
    device: &Device,
    sender: Sender<PwBackendEvent>,
) -> Box<dyn Listener> {
    let sender_clone = sender.clone();
    let listener = device
        .add_listener_local()
        .info(move |info_ref| {
            let has_route_param = info_ref
                .params()
                .iter()
                .any(|p| matches!(p.id(), ParamType::Route));
            if has_route_param {
                let _ = sender_clone.send(PwBackendEvent::Object(PwObjectEvent::DeviceInfo {
                    proxy_id,
                    info: device_from_props(info_ref),
                    params_changed: (info_ref.change_mask().bits()
                        & DeviceChangeMask::PARAMS.bits())
                        != 0,
                }));
            }
        })
        .param(move |_seq, type_id, _, _, param| {
            if ParamType::Route == type_id
                && let Some(props) = parse_route_params(param)
            {
                let _ = sender.send(PwBackendEvent::Object(PwObjectEvent::DeviceRoute {
                    proxy_id,
                    props,
                }));
            };
        });

    Box::new(listener.register())
}

pub fn device_from_props(info_props: &DeviceInfoRef) -> Option<DeviceEntryInfo> {
    let dict = info_props
        .props()
        .and_then(|dict| (!dict.is_empty()).then_some(dict))?;

    let mut info = DeviceEntryInfo {
        id: info_props.id(),
        description: None,
        name: None,
        media_class: None,
        device_icon_name: None,
        api_bluez_icon: None,
    };
    for (k, v) in dict.iter() {
        match k {
            "device.description" => info.description = Some(v.into()),
            "media.class" => info.media_class = Some(v.into()),
            "device.name" => info.name = Some(v.into()),
            "api.bluez5.icon" => info.api_bluez_icon = Some(v.into()),
            "device.icon-name" => info.device_icon_name = Some(v.into()),
            _ => {}
        }
    }
    println!();
    Some(info)
}

pub fn parse_route_params(param: Option<&Pod>) -> Option<DeviceRouteProps> {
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
        device: None,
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
        } else if libspa::sys::SPA_PARAM_ROUTE_device == prop.key {
            if let Value::Int(v) = prop.value {
                out.device = Some(v)
            } else {
                warn_bad_val("Id", "SPA_PARAM_ROUTE_device", &prop.value);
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
    pub device_icon_name: Option<Arc<str>>,
    pub api_bluez_icon: Option<Arc<str>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RouteDirection {
    Input,
    Output,
}
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceRouteProps {
    pub name: Option<Arc<str>>,
    pub index: Option<i32>,
    pub device: Option<i32>,
    pub direction: Option<RouteDirection>,
    pub volume: Option<VolumeProps>,
}

impl DeviceRouteProps {
    pub fn into_pod(self) -> pod::Object {
        let mut props: Vec<pod::Property> = Vec::new();

        if let Some(index) = self.index {
            props.push(pod::Property {
                key: sys::SPA_PARAM_ROUTE_index,
                flags: pod::PropertyFlags::empty(),
                value: Value::Int(index),
            });
        }

        if let Some(device) = self.device {
            props.push(pod::Property {
                key: sys::SPA_PARAM_ROUTE_device,
                flags: pod::PropertyFlags::empty(),
                value: Value::Int(device),
            });
        }
        if let Some(volume) = &self.volume {
            let volume_props = pod::Object {
                type_: sys::SPA_TYPE_OBJECT_Props,
                id: ParamType::Route.as_raw(),
                properties: volume.to_pod_props(),
            };
            props.push(pod::property!(
                SpaProp(sys::SPA_PARAM_ROUTE_props),
                Object,
                volume_props
            ));
        }
        props.push(property!(SpaProp(sys::SPA_PARAM_ROUTE_save), Bool, true));
        libspa::pod::Object {
            type_: sys::SPA_TYPE_OBJECT_ParamRoute,
            id: ParamType::Route.as_raw(),
            properties: props,
        }
    }
}

impl Display for DeviceRouteProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self.name.as_deref().unwrap_or("Unknown name");
        write!(f, " Direction: {:?}", self.direction)?;
        write!(f, "\n Name: {name}")?;
        if let Some(volume) = &self.volume {
            write!(f, "\n Volume:\n{volume}")?;
        }
        Ok(())
    }
}
