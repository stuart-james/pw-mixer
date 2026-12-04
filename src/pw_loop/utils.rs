use crate::audio_state::{self as state};

use libspa::pod::{Value, ValueArray, object, property};
use pipewire::{self as pw, spa};
#[derive(PartialEq, PartialOrd, Eq, Clone, Copy)]
pub struct SpaProp(pub u32);
#[allow(unused)]
impl SpaProp {
    pub const CHANNEL_VOLUME: Self = Self(libspa::sys::SPA_PROP_channelVolumes);
    pub const VOLUME: Self = Self(libspa::sys::SPA_PROP_volume);
    pub const MUTE: Self = Self(libspa::sys::SPA_PROP_mute);

    pub fn as_raw(&self) -> u32 {
        self.0
    }
}

pub fn volume_prop(volume: f32) -> spa::pod::Object {
    object!(
        libspa::utils::SpaTypes::ObjectParamProps,
        spa::param::ParamType::Props,
        property!(SpaProp::VOLUME, Float, volume)
    )
}

pub fn channel_volume_prop(channel_vols: (f32, f32)) -> spa::pod::Object {
    object!(
        libspa::utils::SpaTypes::ObjectParamProps,
        spa::param::ParamType::Props,
        property!(
            SpaProp::CHANNEL_VOLUME,
            ValueArray,
            libspa::pod::ValueArray::Float(vec![channel_vols.0, channel_vols.1])
        )
    )
}

pub fn mute_prop(muted: bool) -> spa::pod::Object {
    object!(
        libspa::utils::SpaTypes::ObjectParamProps,
        spa::param::ParamType::Props,
        property!(SpaProp::CHANNEL_VOLUME, Bool, muted)
    )
}

pub fn get_node_props(
    id: spa::param::ParamType,
    param: Option<&spa::pod::Pod>,
) -> Option<state::NodeProps> {
    if id != pw::spa::param::ParamType::Props {
        return None;
    }

    let obj = match pw::spa::pod::deserialize::PodDeserializer::deserialize_from::<Value>(
        param?.as_bytes(),
    ) {
        Ok((_, Value::Object(v))) => v,
        Ok(_) => return None,
        Err(e) => {
            eprintln!("Error deserializing pod {:?}", e);
            return None;
        }
    };

    let mut props = state::NodeProps {
        volume: None,
        channel_volume: None,
        muted: None,
    };
    for prop in obj.properties.iter() {
        if prop.key == libspa::sys::SPA_PROP_channelVolumes
            && let Value::ValueArray(ValueArray::Float(v)) = &prop.value
            && let Some(left) = v.first()
            && let Some(right) = v.get(1)
        {
            props.channel_volume = Some((*left, *right));
        }

        if prop.key == libspa::sys::SPA_PROP_volume
            && let Value::Float(vol) = prop.value
        {
            props.volume = Some(vol)
        }
        if prop.key == libspa::sys::SPA_PROP_mute
            && let Value::Bool(muted) = prop.value
        {
            props.muted = Some(muted)
        }
    }
    Some(props)
}

pub fn create_node_evt(
    info: &pw::node::NodeInfoRef,
    proxy_id: u32,
) -> Option<state::AudioChangeEvent> {
    let mut media_class: Option<&str> = None;
    let mut name: Option<&str> = None;
    let mut label: Option<&str> = None;
    let mut app_name: Option<&str> = None;

    for (key, value) in info.props()?.iter() {
        match key {
            "media.class" => media_class = Some(value),
            "node.name" => name = Some(value),
            "node.nick" => label = Some(value),
            "application.name" => app_name = Some(value),
            _ => {}
        }
    }

    match media_class {
        Some("Audio/Sink") => Some(state::AudioChangeEvent::SinkDetected(state::AudioSink {
            proxy_id,
            name: String::from(name?),
            label: String::from(label?),
            id: info.id(),
            props: None,
        })),
        Some("Audio/Source") => Some(state::AudioChangeEvent::SourceDetected(
            state::AudioSource {
                proxy_id,
                name: String::from(name?),
                label: String::from(label?),
                id: info.id(),
                props: None,
            },
        )),
        Some("Stream/Input/Audio") => Some(state::AudioChangeEvent::StreamDetected(
            state::AudioStream {
                proxy_id,
                application_name: app_name?.into(),
                id: info.id(),
            },
        )),
        Some(_) | None => None,
    }
}
