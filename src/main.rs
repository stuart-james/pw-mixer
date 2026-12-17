mod pw_backend;
mod pw_mixer;
use pipewire::{self as pw};
use pw_backend::{MsgFromBackend, MsgToBackend};
use std::io::{self, Write, stdout};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use crate::pw_backend::object::node::NodeChangeEvent;
use crate::pw_backend::volume::VolumeProps;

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
            CliCommand::Observe(id) => {
                let _ = pw_tx.send(MsgToBackend::ObserveNode(id));
            }
            CliCommand::SetVolume(id, params) => {
                let _ = pw_tx.send(MsgToBackend::SetVolume(id, params));
                loop {
                    let Ok(msg) = rx.recv_timeout(Duration::from_secs(1)) else {
                        println!("Timeout waiting for nodes");
                        break;
                    };
                    if let MsgFromBackend::Node(evt) = msg
                        && let NodeChangeEvent::PropsChanged(props) = evt
                    {
                        println!("props set: {:?}", props);
                        break;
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
                            && let Some(props) = state.volume
                            && let Some(info) = state.info
                        {
                            println!("Node");
                            println!("Proxy ID: {id}");
                            println!("{}", info);
                            println!("{}", props);
                        }
                        break;
                    }
                }
            }
            CliCommand::ListNode => {
                let _ = pw_tx.send(MsgToBackend::ListNode);
                loop {
                    let Ok(msg) = rx.recv() else {
                        println!("Timeout waiting for nodes");
                        break;
                    };
                    if let MsgFromBackend::ListNodeResp(nodes) = msg {
                        for (id, node) in nodes {
                            if let Some(info) = node.info {
                                println!("Node ({})", id);
                                println!("{}", info);
                                if let Some(props) = node.volume {
                                    println!("{}", props);
                                }
                            }
                        }
                        break;
                    }
                }
            }
            CliCommand::ListMetadata => {
                let _ = pw_tx.send(MsgToBackend::ListMetadata);
                loop {
                    let Ok(msg) = rx.recv() else {
                        println!("Timeout waiting for metadata");
                        break;
                    };
                    if let MsgFromBackend::ListMetadataResp(meta) = msg {
                        for (_, node) in meta {
                            println!("default source: {:?}", node.default_source);
                            println!("default sink: {:?}", node.default_sink);
                        }
                        break;
                    }
                }
            }
            CliCommand::ListDevice => loop {
                let _ = pw_tx.send(MsgToBackend::ListDevice);
                {
                    let Ok(msg) = rx.recv() else {
                        print!("timeout waitin for devices");
                        break;
                    };
                    if let MsgFromBackend::ListDeviceResp(device) = msg {
                        for (id, device) in device {
                            println!("Device");
                            println!("Proxy ID: {}", id);
                            if let Some(route) = device.route {
                                println!("{route}");
                            }
                            println!();
                        }
                        break;
                    }
                }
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
    ListNode,
    ListDevice,
    ListMetadata,
    SetVolume(u32, VolumeProps),
    Node(u32),
    Help,
    Observe(u32),
}

fn help_text<'a>() -> &'a str {
    concat!(
        "Usage: <cmd> [...args]\n",
        "Commands:\n",
        "  ls, list   Node | Device | Metadata\n",
        "  get-node   <id>\n",
        "  set-param  <id> channel-volume=<float>,<float> volume=<float> mute=<1|2>",
        "  observe    <id>\n",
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
        "observe" => Ok(CliCommand::Observe(
            parts
                .next()
                .ok_or(String::from("Observe command requires a Node ID"))?
                .parse::<u32>()
                .map_err(|e| format!("Unable to parse observe command argument Node ID {}", e))?,
        )),

        "ls" | "list" => {
            let arg = parts
                .next()
                .ok_or("List requires an argument: 'DefaultSink' 'DefaultSource' 'Node'")?;
            match arg {
                "Metadata" => Ok(CliCommand::ListMetadata),
                "Node" => Ok(CliCommand::ListNode),
                "Device" => Ok(CliCommand::ListDevice),
                _ => Err(format!("Unexpected list argument {arg}")),
            }
        }
        "set-param" | "set" => {
            let id = parts
                .next()
                .ok_or(String::from("Invalid id"))?
                .parse::<u32>()
                .map_err(|e| format!("Unable to parse ID {}", e))?;

            let mut props = VolumeProps {
                mute: None,
                monitor_mute: None,
                monitor_volumes: None,
                channel_map: None,
                channel_volumes: None,
                volume: None,
            };

            for part in parts {
                let param = parse_param_arg(part)?;
                match param {
                    Param::ChannelVolume(l, r) => {
                        props.channel_volumes = Some([l, r].into());
                    }
                    Param::Volume(v) => props.volume = Some(v),
                    Param::Muted(m) => {
                        props.mute = Some(m);
                    }
                }
            }
            Ok(CliCommand::SetVolume(id, props))
        }
        "get-node" => {
            let id = parts
                .next()
                .ok_or(String::from("node command requires Node ID"))?
                .parse::<u32>()
                .map_err(|e| format!("Unable to parse node command argument Node ID {}", e))?;
            Ok(CliCommand::Node(id))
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
            Ok(0) => Ok(Param::Muted(false)),
            Ok(1) => Ok(Param::Muted(true)),
            Ok(_) => Err("Invalid muted arg".into()),
            Err(_) => Err("Unable to parse channel-volume arg".into()),
        }
    } else {
        Err(format!("Invalid set-param  argument {inp}"))
    }
}
//
//fn handle_event(event: MsgFromBackend) {
//    match event {
//        MsgFromBackend::Metadata(m) => {
//            println!("Metadata Changed");
//            let mut some = false;
//            if let Some(sink) = m.default_sink {
//                println!("Default sink {}", sink);
//                some = true;
//            };
//            if let Some(source) = m.default_source {
//                println!("Default source {}", source);
//                some = true;
//            };
//            if !some {
//                eprintln!("Unknown metadata change");
//            }
//        }
//        MsgFromBackend::ObjectRemoved(r) => {
//            println!("Node removed: {}", r);
//        }
//        MsgFromBackend::QueryNodeResp(id, node) => {
//            println!("Query Node ({}): {:?}", id, node)
//        }
//        MsgFromBackend::Node(n) => match n {
//            NodeChangeEvent::InfoChnaged(i) => {
//                println!("Node info: {:?}", i);
//            }
//            NodeChangeEvent::PropsChanged(p) => {
//                println!("Node parm change: {:?}", p)
//            }
//        },
//        MsgFromBackend::ListNodeResp(nodes) => {
//            for (_, node) in nodes {
//                if let Some(props) = node.props
//                    && let Some(info) = node.info
//                {
//                    println!("Node ({}) {}", info.id, info.nickname);
//                    println!("{:?}", props);
//                }
//            }
//        }
//    }
//}
