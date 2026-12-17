use libspa::{self, param::ParamType, pod::deserialize::PodDeserializer};
use pipewire::{
    channel::Sender,
    device::{Device, DeviceInfoRef},
    proxy::Listener,
    spa::pod::{Pod, Value},
};
use std::{
    collections::HashMap,
    fmt::{Debug, Display},
    sync::Arc,
};

use crate::pw_backend::{MsgToBackend, volume::VolumeProps};

#[allow(unused)]
#[derive(Debug)]
pub struct DeviceEntry {
    pub proxy: Device,
    pub state: DeviceEntryState,
    pub proxy_id: u32,
    pub global_id: Option<u32>,
}


#[allow(unused)]
#[derive(Debug, Clone)]
pub enum DeviceEventMsg {
    InfoChanged(Arc<DeviceEntryInfo>),
    RoutePropsChanged(DeviceRouteProps),
}

impl DeviceEntry {
    pub fn handle_event(&mut self, evt: DeviceEventMsg) {
        match evt {
            DeviceEventMsg::InfoChanged(info) => {
                // should merge?
                self.global_id = info.id;
                self.state.info = info;
            }
            DeviceEventMsg::RoutePropsChanged(props) => {
                self.state.route = Some(props);
            }
        }
    }
    pub fn attach_listener(&self, _id: u32, _sender: Sender<MsgToBackend>) -> Box<dyn Listener> {
        let sender = _sender.clone();
        let listener = self.proxy.add_listener_local().info(move |info| {
            if let Some(updated_info) = Self::get_updated_info(info) {
                _ = sender.send(MsgToBackend::_DeviceEvent(
                    _id,
                    DeviceEventMsg::InfoChanged(Arc::new(DeviceEntryInfo {
                        id: Some(info.id()),
                        props: updated_info,
                    })),
                ));
            };
        });

        let sender = _sender.clone();
        let listener = listener
            .param(move |_seq, type_id, _, _, param| {
                if ParamType::Route == type_id
                    && let Some(props) = Self::get_updated_route_params(param)
                {
                    _ = sender.send(MsgToBackend::_DeviceEvent(
                        _id,
                        DeviceEventMsg::RoutePropsChanged(props),
                    ));
                };
            })
            .register();

        self.proxy.subscribe_params(&[ParamType::Route]);
        Box::new(listener)
    }
    pub fn get_updated_info(new_info: &DeviceInfoRef) -> Option<HashMap<String, String>> {
        let props_iter = new_info.props()?.iter();
        let mut out: HashMap<String, String> = HashMap::new();
        for (k, v) in props_iter {
            out.insert(k.into(), v.into());
        }
        Some(out)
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
}

fn warn_bad_val(exp: &str, param: &str, recv: &Value) {
    eprintln!("Expected {} for {} but recieved {:#?}", exp, param, recv)
}

#[derive(Debug)]
pub struct DeviceEntryInfo {
    pub id: Option<u32>,
    pub props: HashMap<String, String>,
    // "object.serial" "factory.id"
    // "client.id"
    // "device.api"
    // "device.description"
    // "device.name"
    // "media.class"
}

#[derive(Debug, Clone)]
pub enum RouteDirection {
    Input,
    Output,
}
#[derive(Debug, Clone)]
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
