use super::pod::SpaProp;
use libspa::pod::{Object, Value, ValueArray};
use libspa::utils::Id;
use pipewire::spa::pod::{Property, property};

use std::fmt::{Debug, Display};
use std::sync::Arc;
#[derive(Debug, Clone, PartialEq)]

pub struct VolumeProps {
    pub mute: Option<bool>,
    pub channel_map: Option<Arc<[u32]>>,
    pub channel_volumes: Option<Arc<[f32]>>,
    pub volume: Option<f32>,
}
impl Default for VolumeProps {
    fn default() -> Self {
        Self::new()
    }
}
impl VolumeProps {
    pub fn new() -> Self {
        Self {
            mute: None,
            channel_map: None,
            channel_volumes: None,
            volume: None,
        }
    }
    pub fn from_pod_object(obj: &Object) -> Self {
        let mut out = VolumeProps {
            mute: None,
            channel_map: None,
            channel_volumes: None,
            volume: None,
        };

        for prop in obj.properties.iter() {
            if prop.key == libspa::sys::SPA_PROP_mute {
                if let Value::Bool(mute) = prop.value {
                    out.mute = Some(mute);
                }
            } else if prop.key == libspa::sys::SPA_PROP_volume {
                if let Value::Float(vol) = prop.value {
                    out.volume = Some(vol);
                }
            } else if prop.key == libspa::sys::SPA_PROP_channelMap {
                if let Value::ValueArray(ValueArray::Id(ids)) = &prop.value {
                    out.channel_map = Some(ids.iter().map(|id| id.0).collect());
                }
            } else if prop.key == libspa::sys::SPA_PROP_channelVolumes
                && let Value::ValueArray(ValueArray::Float(vols)) = &prop.value
            {
                out.channel_volumes = Some(Arc::from(vols.as_slice()));
            }
        }
        out
    }

    //pub fn into_pod_props(self) -> Vec<Property> {
    //    volume_to_pod_props(self)
    //}
    pub fn to_pod_props(&self) -> Vec<Property> {
        volume_to_pod_props(Self {
            mute: self.mute,
            volume: self.volume,
            channel_volumes: self.channel_volumes.clone(),
            channel_map: self.channel_map.clone(),
        })
    }
    pub fn is_not_empty(&self) -> bool {
        for v in [
            self.volume.is_some(),
            self.channel_map.is_some(),
            self.channel_volumes.is_some(),
            self.mute.is_some(),
        ] {
            if v {
                return true;
            }
        }
        false
    }
    pub fn to_merged(&self, other: &Self) -> Self {
        let mut out = self.clone();
        if self.volume != other.volume && other.volume.is_some() {
            out.volume = other.volume;
        }
        if other.channel_volumes.is_some() {
            out.channel_volumes = other.channel_volumes.clone()
        }
        if other.mute.is_some() && self.mute != other.mute {
            out.mute = other.mute;
        }
        out
    }
    pub fn linear_volume(&self) -> Option<f32> {
        self.channel_volumes
            .as_deref()
            .and_then(|v| v.first())
            .cloned()
            .or(self.volume)
            .map(|v| v.cbrt())
    }
}

impl Display for VolumeProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if !self.is_not_empty() {
            return Ok(());
        }
        if let Some(mute) = &self.mute {
            write!(f, "  Mute: {mute}")?;
        }
        if let Some(vols) = &self.channel_volumes
            && !vols.is_empty()
        {
            write!(f, "\n  Channel volumes: (")?;
            write_comma_sep(f, vols)?;
            write!(f, ")")?;
        };
        if let Some(chans) = &self.channel_map
            && !chans.is_empty()
        {
            write!(f, "\n  Channels: (")?;
            write_comma_sep(f, chans)?;
            write!(f, ")")?;
        }
        Ok(())
    }
}
fn write_comma_sep<T>(f: &mut std::fmt::Formatter<'_>, vals: &[T]) -> std::fmt::Result
where
    T: Display,
{
    for (i, v) in vals.iter().enumerate() {
        if i > 0 {
            write!(f, ", ")?;
        }
        write!(f, "{v}")?;
    }
    Ok(())
}

pub fn volume_to_pod_props(props: VolumeProps) -> Vec<Property> {
    let mut properties: Vec<Property> = Vec::new();
    if let Some(channel_vols) = props.channel_volumes {
        properties.push(property!(
            SpaProp::CHANNEL_VOLUMES,
            ValueArray,
            libspa::pod::ValueArray::Float(channel_vols.to_vec())
        ));
    }
    if let Some(volume) = props.volume {
        properties.push(property!(SpaProp::VOLUME, Float, volume));
    }
    if let Some(muted) = props.mute {
        properties.push(property!(SpaProp::MUTE, Bool, muted));
    }
    if let Some(channel_map) = props.channel_map {
        properties.push(property!(
            SpaProp::CHANNEL_MAP,
            ValueArray,
            ValueArray::Id(channel_map.iter().map(|id| Id(*id)).collect())
        ));
    }
    properties
}
