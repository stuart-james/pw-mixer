use std::{cell::Cell, rc::Rc, sync::Arc};

use pipewire::{channel::Sender, metadata::Metadata, proxy::Listener};
use serde::Deserialize;
use serde_json;

use crate::pw_backend::MsgToBackend;

#[derive(Debug, Clone)]
pub struct MetadataEntryState {
    pub default_sink: Option<Arc<str>>,
    pub default_source: Option<Arc<str>>,
}

#[allow(unused)]
#[derive(Debug)]
pub struct MetadataEntry {
    pub proxy: Metadata,
    pub state: MetadataEntryState,
    pub global_id: u32,
    pub observed: Rc<Cell<bool>>,
}

#[derive(Deserialize, Debug)]
struct DefaultNode {
    name: String,
}

fn get_default_name(key: &str, value: &str) -> (Option<String>, i32) {
    let node: serde_json::Result<DefaultNode> = serde_json::from_str(value);

    match node {
        Ok(node) => {
            println!("Metadata match- {key}: {:?}", node);
            (Some(node.name), 0)
        }
        Err(err) => {
            eprintln!("metadata match: default node invalid json {}", err);
            (None, 1)
        }
    }
}

impl MetadataEntry {
    pub fn new(proxy: Metadata, global_id: u32) -> Self {
        Self {
            proxy,
            state: MetadataEntryState {
                default_sink: None,
                default_source: None,
            },
            global_id,
            observed: Rc::new(false.into()),
        }
    }
    pub fn handle_event(&mut self, _msg: MetadataEntryState) -> Option<MetadataEntryState> {
        let mut changed = false;

        let default_sink = &self.state.default_sink;
        let default_src = &self.state.default_source;

        if let Some(cur_name) = default_src
            && let Some(name) = _msg.default_source
            && cur_name != &name
        {
            self.state.default_source = Some(name);
            changed = true;
        }
        if let Some(cur_name) = default_sink
            && let Some(name) = _msg.default_sink
            && cur_name != &name
        {
            self.state.default_sink = Some(name);
            changed = true;
        }
        if changed {
            Some(self.state.clone())
        } else {
            None
        }
    }
    pub fn attach_listener(&self, id: u32, sender: Sender<MsgToBackend>) -> Box<dyn Listener> {
        let listener = self
            .proxy
            .add_listener_local()
            .property(move |subject, key, type_, value| {
                let def_source_key = "default.configured.audio.source";
                let def_sink_key = "default.configured.audio.sink";
                if subject == 0
                    && type_ != Some("Spa:String:JSON")
                    && let Some(key) = key.and_then(|key| {
                        (key == def_source_key || key == def_sink_key).then_some(key)
                    })
                    && let Some(json_str) = value
                    && let (Some(name), exit) = get_default_name(key, json_str)
                {
                    if key == def_source_key {
                        _ = sender.send(MsgToBackend::_MetadataEvent(
                            id,
                            MetadataEntryState {
                                default_source: Some(Arc::from(name)),
                                default_sink: None,
                            },
                        ));
                    } else if key == def_sink_key {
                        _ = sender.send(MsgToBackend::_MetadataEvent(
                            id,
                            MetadataEntryState {
                                default_sink: Some(Arc::from(name)),
                                default_source: None,
                            },
                        ));
                    }
                    return exit;
                }
                0
            })
            .register();
        Box::new(listener)
    }
}
