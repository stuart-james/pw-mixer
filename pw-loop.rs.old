use crate::audio_state::{self as state};
mod utils;
use pipewire::{self as pw};
use pw::{
    proxy::{self, ProxyT},
    types::ObjectType,
};
use serde::Deserialize;
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::mpsc::Sender};

struct Proxies {
    proxies_t: HashMap<u32, Box<dyn proxy::ProxyT>>,
    listeners: HashMap<u32, Vec<Box<dyn proxy::Listener>>>,
    nodes: HashMap<u32, Rc<RefCell<pw::node::Node>>>,
}

impl Proxies {
    fn new() -> Self {
        Self {
            proxies_t: HashMap::new(),
            listeners: HashMap::new(),
            nodes: HashMap::new(),
        }
    }
    fn get_node(&self, id: &u32) -> Option<Rc<RefCell<pw::node::Node>>> {
        if let Some(node) = self.nodes.get(id) {
            return Some(node.clone());
        }
        None
    }
    fn add_node(
        &mut self,
        id: u32,
        node: Rc<RefCell<pw::node::Node>>,
        listener: Box<dyn proxy::Listener>,
    ) {
        self.nodes.insert(id, node);
        let v = self.listeners.entry(id).or_default();
        v.push(listener);
    }
    fn add_proxy_t(&mut self, proxy_t: Box<dyn proxy::ProxyT>, listener: Box<dyn proxy::Listener>) {
        let proxy_id = {
            let proxy = proxy_t.upcast_ref();
            proxy.id()
        };

        let v = self.listeners.entry(proxy_id).or_default();
        v.push(listener);
    }
    fn add_proxy_listener(&mut self, proxy_id: u32, listener: proxy::ProxyListener) {
        let v = self.listeners.entry(proxy_id).or_default();
        v.push(Box::new(listener));
    }
    fn remove(&mut self, proxy_id: u32) {
        self.proxies_t.remove(&proxy_id);
        self.nodes.remove(&proxy_id);
        self.listeners.remove(&proxy_id);
    }
}

#[derive(Clone, Copy)]
struct NodeData {
    proxy_id: u32,
    node_id: Option<u32>,
    kind: state::NodeKind,
}

impl NodeData {
    fn new(proxy_id: u32) -> Self {
        Self {
            proxy_id,
            node_id: None,
            kind: state::NodeKind::Unknown,
        }
    }
}

type NodeId = u32;

#[allow(unused)]
pub enum MessageToPw {
    Terminate,
    Cmd(NodeId, state::NodeCmd),
}

#[derive(Deserialize, Debug)]
struct DefaultNode {
    name: String,
}
pub fn pw_thread(
    pw_rx: pipewire::channel::Receiver<MessageToPw>,
    pw_tx: pipewire::channel::Sender<MessageToPw>,
    _tx: Sender<state::AudioChangeEvent>,
) -> Result<(), pw::Error> {
    let main_loop = pw::main_loop::MainLoopRc::new(None)?;

    let context = pw::context::ContextRc::new(&main_loop, None)?;

    let core = context.connect_rc(None)?;

    let main_loop_weak = main_loop.downgrade();
    let _listener = core
        .add_listener_local()
        .info(|info| {
            dbg!(info);
        })
        .done(|_id, _seq| {
            // TODO
        })
        .error(move |id, seq, res, message| {
            eprintln!("error id:{} seq:{} res:{}: {}", id, seq, res, message);

            if id == 0
                && let Some(main_loop) = main_loop_weak.upgrade()
            {
                main_loop.quit();
            }
        })
        .register();

    let registry = core.get_registry_rc()?;
    //let registry_weak = registry.downgrade();

    // Proxies and their listeners need to stay alive so store them here
    let proxies = Rc::new(RefCell::new(Proxies::new()));
    let tx = _tx.clone();
    let tx2 = _tx.clone();

    let main_loop_weak = main_loop.downgrade();
    let weak_proxies = Rc::downgrade(&proxies);
    let _receiver = pw_rx.attach(main_loop.loop_(), {
        move |msg| match msg {
            MessageToPw::Terminate => {
                if let Some(main_loop) = main_loop_weak.upgrade() {
                    main_loop.quit();
                }
            }
            MessageToPw::Cmd(id, cmd) => {
                println!("Cmd recieved");
                let proxies = weak_proxies.upgrade();
                if let Some(node) = proxies.and_then(|p| p.borrow().get_node(&id)) {
                    println!("updating node param {}", id);
                    let obj = match cmd {
                        state::NodeCmd::ChannelVolume(vol) => utils::channel_volume_prop(vol),
                        state::NodeCmd::Volume(vol) => utils::volume_prop(vol),
                        state::NodeCmd::Mute(muted) => utils::mute_prop(muted),
                    };
                    dbg!(&obj);
                    let values = pw::spa::pod::serialize::PodSerializer::serialize(
                        std::io::Cursor::new(Vec::new()),
                        &pw::spa::pod::Value::Object(obj),
                    )
                    .unwrap()
                    .0
                    .into_inner();

                    node.borrow().set_param(
                        pw::spa::param::ParamType::Props,
                        0,
                        pw::spa::pod::Pod::from_bytes(&values).unwrap(),
                    );
                }
            }
        }
    });

    let registry_weak = registry.downgrade();
    let _registry_listener = registry
        .add_listener_local()
        .global(move |obj| {
            let sender = tx.clone();
            let param_sender = sender.clone();
            if let Some(registry) = registry_weak.upgrade() {
                let p: Option<(Box<dyn proxy::ProxyT>, Box<dyn proxy::Listener>)> = match obj.type_
                {
                    ObjectType::Node => {
                        let node: Rc<RefCell<pw::node::Node>> =
                            Rc::new(RefCell::new(registry.bind(obj).unwrap()));

                        let borrowed_node = node.borrow_mut();
                        let node_proxy = borrowed_node.upcast_ref();
                        let proxy_id = node_proxy.id();
                        let node_data = Rc::new(RefCell::new(NodeData::new(proxy_id)));

                        let node_data_weak = Rc::downgrade(&node_data);
                        let obj_listener = borrowed_node.add_listener_local().info(move |info| {
                            let node_data = node_data_weak.upgrade().unwrap();
                            if let Some(evt) = utils::create_node_evt(info, proxy_id) {
                                match evt {
                                    state::AudioChangeEvent::SourceDetected(_) => {
                                        node_data.borrow_mut().kind = state::NodeKind::Source
                                    }
                                    state::AudioChangeEvent::SinkDetected(_) => {
                                        node_data.borrow_mut().kind = state::NodeKind::Sink;
                                        node_data.borrow_mut().node_id = Some(info.id());
                                        sender.send(evt).unwrap();
                                    }
                                    _ => {}
                                };
                            };
                        });

                        let node_data_weak = Rc::downgrade(&node_data);
                        let obj_listener = obj_listener
                            .param(move |_, id, _index, _next, param| {
                                let node_data = node_data_weak.upgrade().unwrap();
                                if let Some(node_props) = utils::get_node_props(id, param)
                                    && let Some(node_id) = node_data.borrow().node_id
                                {
                                    param_sender
                                        .send(state::AudioChangeEvent::NodeParamChange((
                                            node_id,
                                            node_data.borrow().kind,
                                            node_props,
                                        )))
                                        .unwrap()
                                };
                            })
                            .register();

                        borrowed_node.subscribe_params(&[libspa::param::ParamType::Props]);
                        let proxies_weak = Rc::downgrade(&proxies);
                        let node_removed_listener = node_proxy
                            .add_listener_local()
                            .removed(move || {
                                if let Some(nodes) = proxies_weak.upgrade() {
                                    nodes.borrow_mut().remove(node_data.borrow().proxy_id);
                                }
                            })
                            .register();

                        proxies.borrow_mut().add_node(
                            proxy_id,
                            node.clone(),
                            Box::new(obj_listener),
                        );
                        proxies
                            .borrow_mut()
                            .add_proxy_listener(proxy_id, node_removed_listener);
                        None
                    }
                    ObjectType::Metadata => {
                        let metadata: pw::metadata::Metadata = registry.bind(obj).unwrap();
                        let obj_listener = metadata
                            .add_listener_local()
                            .property(move |subject, key, type_, value| {
                                let def_source_key = "default.configured.audio.source";
                                let def_sink_key = "default.configured.audio.sink";

                                if subject == 0
                                    && type_ == Some("Spa:String:JSON")
                                    && let Some(key) = key
                                    && let Some(json_str) = value
                                    && (key == def_source_key || key == def_sink_key)
                                {
                                    let node: serde_json::Result<DefaultNode> =
                                        serde_json::from_str(json_str);
                                    let node_name = match node {
                                        Ok(node) => {
                                            println!("Metadata match- {key}: {:?}", node);
                                            node.name
                                        }
                                        Err(err) => {
                                            eprintln!(
                                                "metadata match: default node invalid json {}",
                                                err
                                            );
                                            return 0;
                                        }
                                    };
                                    let evt = if key == def_sink_key {
                                        state::AudioChangeEvent::DefaultSource(node_name)
                                    } else {
                                        state::AudioChangeEvent::DefaultSink(node_name)
                                    };

                                    _ = sender.send(evt)
                                }
                                0
                            })
                            .register();

                        Some((Box::new(metadata), Box::new(obj_listener)))
                    }
                    _ => None,
                };
                if let Some((proxy_spe, listener_spe)) = p {
                    let proxy = proxy_spe.upcast_ref();
                    let proxy_id = proxy.id();
                    // Use a weak ref to prevent references cycle between Proxy and proxies:
                    // - ref on proxies in the closure, bound to the Proxy lifetime
                    // - proxies owning a ref on Proxy as well
                    let proxies_weak = Rc::downgrade(&proxies);
                    let listener = proxy
                        .add_listener_local()
                        .removed(move || {
                            if let Some(proxies) = proxies_weak.upgrade() {
                                proxies.borrow_mut().remove(proxy_id);
                            }
                        })
                        .register();
                    proxies.borrow_mut().add_proxy_t(proxy_spe, listener_spe);
                    proxies.borrow_mut().add_proxy_listener(proxy_id, listener);
                }
            }
        })
        .global_remove(move |id| {
            _ = tx2.send(state::AudioChangeEvent::NodeRemoved(id));
        })
        .register();

    main_loop.run();

    Ok(())
}
