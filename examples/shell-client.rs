use pw_mixer::{MixerEvent, PwBackendEvent, MixerCommand, VolumeProps, start_mixer_backend};
use pipewire::{self as pw};
use std::io::{self, Write, stdout};
use std::sync::mpsc::{self, channel};
use std::thread;
use std::time::Duration;

fn main() {
    let (pw_tx, pw_rx) = pw::channel::channel::<PwBackendEvent>();
    let (tx, rx) = channel();
    let backend_sender = pw_tx.clone();
    _ = thread::spawn(|| {
        start_mixer_backend(pw_rx, backend_sender, tx).expect("thread to start");
    });
    run_pw_shell(rx, pw_tx);
}

pub fn run_pw_shell(rx: mpsc::Receiver<MixerEvent>, pw_tx: pw::channel::Sender<PwBackendEvent>) {
    let mut seq = 1000;
    loop {
        print!("> ");
        stdout().flush().unwrap();
        let mut input = String::new();
        io::stdin()
            .read_line(&mut input)
            .expect("Failed to read line");

        let cmd = match shell::parse_input(input, seq) {
            Ok((cmd, next_seq)) => {
                seq = next_seq;
                cmd
            }
            Err(e) => {
                eprintln!("{}", e);
                continue;
            }
        };
        match cmd {
            shell::ShellCommand::Help => {
                println!("{}", shell::help_text());
            }
            shell::ShellCommand::SupportedSoon(text) => {
                println!("{}", text);
            }
            shell::ShellCommand::PwCommand(cmd) => {
                _ = pw_tx.send(PwBackendEvent::Command(cmd.clone()));
                match &cmd {
                    MixerCommand::ListNodes(seq) => {
                        while let Ok(resp) = rx.recv_timeout(Duration::from_millis(200)) {
                            if let MixerEvent::ListNodesResp(recv_seq, nodes) = resp
                                && &recv_seq == seq
                            {
                                let nodes_iter = nodes.0.iter();
                                for (i, node) in nodes_iter.enumerate() {
                                    println!("{i}: Node ({})", node.proxy_id);
                                    if let Some(info) = &node.info {
                                        println!("{}", info);
                                    }
                                    if let Some(props) = &node.volume {
                                        println!(" {}", props);
                                    }
                                }
                                break;
                            }
                        }
                    }
                    MixerCommand::GetVolume(id) => {
                        while let Ok(resp) = rx.recv_timeout(Duration::from_millis(200)) {
                            if let MixerEvent::GetVolumeResp(msg) = resp
                                && id == &msg.0
                            {
                                if let Some(vol) = msg.1 {
                                    println!("Volume for ({})\n{}\n", id, vol)
                                } else {
                                    println!("Could not find volume for id {}", id);
                                }
                                break;
                            }
                        }
                    }
                    MixerCommand::ListDevices(seq) => {
                        while let Ok(resp) = rx.recv_timeout(Duration::from_millis(200)) {
                            if let MixerEvent::ListDevicesResp(recv_seq, devices) = resp
                                && &recv_seq == seq
                            {
                                for device in devices.0.iter() {
                                    println!("Device ({})", device.id);
                                    println!(" Id: {}", device.id);
                                    if let Some(name) = &device.name {
                                        println!(" Name: {}", name)
                                    }
                                    if let Some(desc) = &device.description {
                                        println!(" Description: {}", desc);
                                    }
                                }
                                break;
                            }
                        }
                    }
                    MixerCommand::GetDeviceRoutes(id) => {
                        while let Ok(resp) = rx.recv_timeout(Duration::from_millis(200)) {
                            if let MixerEvent::GetDeviceRoutesResp(routes_resp) = resp
                                && &routes_resp.0 == id
                                && let Some(routes) = routes_resp.1
                            {
                                println!("Device ({})", routes_resp.0);
                                for route in routes {
                                    println!(
                                        "-Route ({})\n{}",
                                        route
                                            .index
                                            .map(|ind| ind.to_string())
                                            .unwrap_or("[unknown index]".into()),
                                        route
                                    );
                                }
                                break;
                            }
                        }
                    }
                    MixerCommand::Graph(seq) => {
                        while let Ok(resp) = rx.recv_timeout(Duration::from_millis(200)) {
                            if let MixerEvent::GraphResp(recv_seq, graph) = resp
                                && &recv_seq == seq
                            {
                                for (dev, nodes) in graph.0 {
                                    println!(
                                        "Device {} ({})",
                                        dev.description.unwrap_or("[unknown name]".into()),
                                        dev.id
                                    );

                                    for node in nodes {
                                        let node_name = node
                                            .info
                                            .and_then(|info| info.node_nick)
                                            .unwrap_or("[unknown name]".into());
                                        println!();
                                        println!("\t Node {} ({})", node_name, node.proxy_id)
                                    }
                                }
                            }
                        }
                    }
                    MixerCommand::SetVolume(id, _) => {
                        while let Ok(resp) = rx.recv_timeout(Duration::from_millis(200)) {
                            if let MixerEvent::SetVolumeResp(set_vol_resp) = resp
                                && &set_vol_resp.0 == id
                            {
                                if let Err(err) = set_vol_resp.1 {
                                    println!("{:?}", err)
                                } else {
                                    println!("OK");
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}



pub enum ShellCommand {
    PwCommand(MixerCommand),
    Help,
    SupportedSoon(String),
}

#[derive(Debug)]
enum Param {
    ChannelVolume(f32, f32),
    Volume(f32),
    Muted(bool),
}

pub fn help_text<'a>() -> &'a str {
    concat!(
        "Usage: <cmd> [...args]\n",
        "Commands:\n",
        "  ls, list   Node | Device | Metadata\n",
        "  get-node   <id>\n",
        "  set-param  <id> [channel-volume=<float>,<float>] [volume=<float>] [mute=<1|2>]\n",
        "  get-volume <id>\n",
        "  get-routes <id>\n",
    )
}

///  <command> [...args]
///  ls  DefaultSink | DefaultSource | Nodes
///  set-param [channel-volume=float,float]  [volume=float] [mute=1|0]
pub fn parse_input(inp: String, seq: u32) -> Result<(ShellCommand, u32), String> {
    let mut parts = inp.split_whitespace().peekable();
    let cmd = parts.next().ok_or("Command is required")?;

    use MixerCommand as PWC;
    use ShellCommand as SC;

    match cmd {
        "help" => Ok((ShellCommand::Help, seq)),
        "ls" | "list" => {
            let arg = parts
                .next()
                .ok_or("List requires an argument: 'DefaultSink' 'DefaultSource' 'Node'")?;
            match arg {
                "Metadata" => Ok((
                    SC::SupportedSoon("list Metadata will be supported soon".into()),
                    seq,
                )),
                "Node" => Ok((SC::PwCommand(PWC::ListNodes(seq + 1)), seq + 1)),
                "Device" => Ok((SC::PwCommand(PWC::ListDevices(seq + 1)), seq + 1)),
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
            Ok((SC::PwCommand(PWC::SetVolume(id, props)), seq))
        }
        "get-volume" => {
            let id = parts
                .next()
                .ok_or(String::from("node command requires Node ID"))?
                .parse::<u32>()
                .map_err(|e| format!("Unable to parse node command argument Node ID {}", e))?;
            Ok((SC::PwCommand(PWC::GetVolume(id)), seq))
        }
        "get-routes" => {
            let id = parts
                .next()
                .ok_or(String::from("node command requires Node ID"))?
                .parse::<u32>()
                .map_err(|e| format!("Unable to parse node command argument Node ID {}", e))?;
            Ok((SC::PwCommand(PWC::GetDeviceRoutes(id)), seq))
        }
        "get-node" => {
            let id = parts
                .next()
                .ok_or(String::from("node command requires Node ID"))?
                .parse::<u32>()
                .map_err(|e| format!("Unable to parse node command argument Node ID {}", e))?;
            Ok((SC::PwCommand(PWC::GetNode(id)), seq))
        }
        "graph" => Ok((SC::PwCommand(PWC::Graph(seq + 1)), seq + 1)),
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

    if prop == "channel-volume" {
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
