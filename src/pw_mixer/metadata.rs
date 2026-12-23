use crate::pw_mixer::{
    error::{AppError, ErrorKind},
    event::{PwBackendEvent, PwObjectEvent},
};
use pipewire::{
    channel::Sender,
    metadata::Metadata,
    proxy::{self, Listener},
};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct MetadataEntryState {
    pub default_sink: Option<Arc<str>>,
    pub default_source: Option<Arc<str>>,
}

#[allow(unused)]
#[derive(Debug)]
pub struct MetadataEntry {
    pub state: MetadataEntryState,
    pub global_id: u32,
}

#[derive(Deserialize, Debug)]
struct DefaultNode {
    name: String,
}

fn get_default_name(value: Option<&str>) -> Result<Option<Arc<str>>, AppError> {
    if let Some(value) = value {
        let node: serde_json::Result<DefaultNode> = serde_json::from_str(value);
        node.map_err(|e| {
            AppError::new(
                ErrorKind::NodeInfo,
                "Error getting parsing node default json".into(),
                Some(Box::new(e)),
            )
        })
        .map(|n| Some(n.name.into()))
    } else {
        Ok(None)
    }
}

#[derive(Debug, Clone)]
pub enum MetadataChange {
    DefaultSink(Option<Arc<str>>),
    DefaultSource(Option<Arc<str>>),
    AllKeysCleared,
}

pub fn add_metadata_listener(
    proxy_id: u32,
    metadata: &Metadata,
    sender: Sender<PwBackendEvent>,
) -> Box<dyn Listener> {
    let listener = metadata
        .add_listener_local()
        .property(move |_subject, key, type_, value| {
            let msg = match (key, type_) {
                (None, _) => Ok(PwObjectEvent::Metadata {
                    proxy_id,
                    msg: MetadataChange::AllKeysCleared,
                }),
                (Some("default.configured.audio.source"), Some("Spa:String:JSON")) => {
                    get_default_name(value).map(|name| PwObjectEvent::Metadata {
                        proxy_id,
                        msg: MetadataChange::DefaultSource(name),
                    })
                }
                (Some("default.configured.audio.sink"), Some("Spa:String:JSON")) => {
                    get_default_name(value).map(|name| PwObjectEvent::Metadata {
                        proxy_id,
                        msg: MetadataChange::DefaultSink(name),
                    })
                }
                (Some(_), _) => return 0,
            };
            if let Ok(msg) = msg {
                _ = sender.send(PwBackendEvent::Object(msg));
            };
            //Err(e) => PwBackendEvent::Object(PwObjectEvent::Error(e)),
            0
        })
        .register();

    Box::new(listener)
}
