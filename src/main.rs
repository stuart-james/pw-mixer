mod pw_backend;
use pipewire::{self as pw};
use pw_backend::{MsgFromBackend, MsgToBackend, object::node::NodeChangeEvent};
use std::io::{self, Write, stdout};
use std::sync::mpsc::channel;
use std::thread;

use crate::pw_backend::object::node::NodeProps;

fn main() {
    let (pw_tx, pw_rx) = pw::channel::channel::<MsgToBackend>();
    let (tx, rx) = channel::<MsgFromBackend>();
    let backend_sender = pw_tx.clone();

    thread::spawn(|| {
        pw_backend::run(pw_rx, backend_sender, tx).expect("thread to start");
    });

    loop {
        print!("> ");
        stdout().flush().unwrap();
        let mut input = String::new();
        io::stdin()
            .read_line(&mut input)
            .expect("Failed to read line");

        let cmd = match parse_input(input) {
            Ok(cmd) => cmd,
            Err(e) => {
                eprintln!("{}", e);
                continue;
            }
        };
        match cmd {
            CliCommand::SetParam(id, params) => {
                let _ = pw_tx.send(MsgToBackend::SetParam(id, params));

                loop {
                    let Ok(msg) = rx.recv() else {
                        println!("Timeout waiting for nodes");
                        break;
                    };
                    if let MsgFromBackend::Node(evt) = msg
                        && let NodeChangeEvent::PropsChanged(props) = evt
                    {
                        println!("props set: {:?}", props);
                    }
                }
            }
            CliCommand::Node(id) => {
                let _ = pw_tx.send(MsgToBackend::QueryNode(id));

                loop {
                    let Ok(msg) = rx.recv() else {
                        println!("Timeout waiting for nodes");
                        break;
                    };
                    if let MsgFromBackend::QueryNodeResp(id, state) = msg {
                        if let Some(state) = state
                            && let Some(props) = state.props
                            && let Some(info) = state.info
                        {
                            println!("Node ({}) {}", info.id, info.nickname);
                            println!("{:?}", props);
                            println!("Proxy ID: {id}");
                        }
                        break;
                    }
                }
            }
            CliCommand::List(kind) => match kind {
                ListOpts::Nodes => {
                    let _ = pw_tx.send(MsgToBackend::ListNodes);
                    loop {
                        let Ok(msg) = rx.recv() else {
                            println!("Timeout waiting for nodes");
                            break;
                        };
                        if let MsgFromBackend::ListNodeResp(nodes) = msg {
                            for (id, node) in nodes {
                                if let Some(props) = node.props
                                    && let Some(info) = node.info
                                {
                                    println!("Node ({}) {}", info.id, info.nickname);
                                    println!("{:?}", props);
                                    println!("Proxy ID: {id}");
                                }
                            }
                            break;
                        }
                    }
                }
                ListOpts::DefaultSink => {}
                ListOpts::DefaultSource => {}
            },
            CliCommand::Help => println!("{}", help_text()),
        }
    }
}

#[derive(Debug)]
enum Param {
    ChannelVolume(f32, f32),
    Volume(f32),
    Muted(bool),
}

#[derive(Debug)]
enum ListOpts {
    DefaultSink,
    DefaultSource,
    Nodes,
}

#[derive(Debug)]
enum CliCommand {
    List(ListOpts),
    SetParam(u32, NodeProps),
    Node(u32),
    Help,
}

fn help_text<'a>() -> &'a str {
    concat!(
        "Usage: <cmd> [...args]\n",
        "Commands:\n",
        "  ls, list   Node | DefaultSink | DefaultSource\n",
        "  node       <id>\n",
        "  set-param  <id> channel-volume=<float>,<float> volume=<float> mute=<1|2>",
    )
}

//  <command> [...args]
//  ls  DefaultSink | DefaultSource | Nodes
//  set-param [channel-volume=float,float]  [volume=float] [mute=1|0]
//
fn parse_input(inp: String) -> Result<CliCommand, String> {
    let mut parts = inp.split_whitespace().peekable();
    let cmd = parts.next().ok_or("Command is required")?;

    match cmd {
        "help" => Ok(CliCommand::Help),
        "ls" | "list" => {
            let arg = parts
                .next()
                .ok_or("List requires an argument: 'DefaultSink' 'DefaultSource' 'Node'")?;
            match arg {
                "DefaultSink" => Ok(CliCommand::List(ListOpts::DefaultSink)),
                "DefaultSource" => Ok(CliCommand::List(ListOpts::DefaultSource)),
                "Node" => Ok(CliCommand::List(ListOpts::Nodes)),
                _ => Err(format!("Unexpected list argument {arg}")),
            }
        }
        "set-param" | "set" => {
            if let Some(id_str) = parts.next()
                && let Ok(id) = id_str.parse::<u32>()
            {
                let mut props = NodeProps {
                    volume: None,
                    muted: None,
                    channel_volume: None,
                };
                for part in parts {
                    let param = parse_param_arg(part)?;
                    match param {
                        Param::ChannelVolume(l, r) => {
                            props.channel_volume = Some((l, r));
                        }
                        Param::Volume(v) => props.volume = Some(v),
                        Param::Muted(m) => {
                            props.muted = Some(m);
                        }
                    }
                }
                Ok(CliCommand::SetParam(id, props))
            } else {
                Err("Invalid id".into())
            }
        }
        "node" => {
            if let Some(v) = parts.next() {
                if let Ok(id) = v.parse::<u32>() {
                    Ok(CliCommand::Node(id))
                } else {
                    Err("Invalid Node id".into())
                }
            } else {
                Err("Node id is required".into())
            }
        }
        _ => Err(format!("Invalid command {cmd}")),
    }
}

fn parse_param_arg(inp: &str) -> Result<Param, String> {
    let mut prop = String::new();
    let mut value = String::new();
    let mut value2 = String::new();
    let mut i = 0;

    let mut curr: &mut String = &mut prop;

    while i < inp.len() {
        let st = inp.get(i..i + 1).unwrap();
        if st == "=" {
            curr = &mut value;
        } else if st == "," {
            curr = &mut value2
        } else if st != "'" || st != "\"" {
            curr.push_str(st);
        }
        i += 1;
    }

    if prop.as_str() == "channel-volume" {
        let ch = value.parse::<f32>();
        let ch2 = value2.parse::<f32>();
        if let Ok(ch) = ch {
            Ok(Param::ChannelVolume(ch, ch2.unwrap_or(ch)))
        } else {
            Err("Unable to parse channel volume arg".into())
        }
    } else if prop == "volume" {
        if let Ok(vol) = value.parse::<f32>() {
            Ok(Param::Volume(vol))
        } else {
            Err("Unable to parse channel-volume arg".into())
        }
    } else if prop == "mute" {
        match value.parse::<u32>() {
            Ok(0) => Ok(Param::Muted(true)),
            Ok(1) => Ok(Param::Muted(false)),
            Ok(_) => Err("Invalid muted arg".into()),
            Err(_) => Err("Unable to parse channel-volume arg".into()),
        }
    } else {
        Err(format!("Invalid set-param  argument {inp}"))
    }
}
fn handle_event(event: MsgFromBackend) {
    match event {
        MsgFromBackend::Metadata(m) => {
            println!("Metadata Changed");
            let mut some = false;
            if let Some(sink) = m.default_sink {
                println!("Default sink {}", sink);
                some = true;
            };
            if let Some(source) = m.default_source {
                println!("Default source {}", source);
                some = true;
            };
            if !some {
                eprintln!("Unknown metadata change");
            }
        }
        MsgFromBackend::ObjectRemoved(r) => {
            println!("Node removed: {}", r);
        }
        MsgFromBackend::QueryNodeResp(id, node) => {
            println!("Query Node ({}): {:?}", id, node)
        }
        MsgFromBackend::Node(n) => match n {
            NodeChangeEvent::InfoChnaged(i) => {
                println!("Node info: {:?}", i);
            }
            NodeChangeEvent::PropsChanged(p) => {
                println!("Node parm change: {:?}", p)
            }
        },
        MsgFromBackend::ListNodeResp(nodes) => {
            for (_, node) in nodes {
                if let Some(props) = node.props
                    && let Some(info) = node.info
                {
                    println!("Node ({}) {}", info.id, info.nickname);
                    println!("{:?}", props);
                }
            }
        }
    }
}
