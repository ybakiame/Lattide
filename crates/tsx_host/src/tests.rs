use super::*;
use serde_json::{Value, json};

fn request(event: &str, surface: &str, button: u16) -> Value {
    json!({"event":event,"surface":surface,"button":button,"data":{"clock":"09:41","percent":72}})
}

fn bundle(module: impl AsRef<str>) -> Value {
    json!({"protocol":ExtensionProtocol::CURRENT,"module":module.as_ref()})
}

#[test]
fn rejects_missing_or_mismatched_protocol_before_loading_a_module() {
    let module = "throw Error('must not run')";
    let mut input = json!({"module":module});
    for protocol in [
        None,
        Some(json!({"api":1,"wire":1})),
        Some(json!({"api":2,"wire":2})),
    ] {
        if let Some(value) = protocol {
            input["protocol"] = value;
        }
        let frames = run(&[input.clone(), request("init", "bar", 0)]);
        assert_eq!(frames.len(), 1);
        assert!(frames[0]["error"].as_str().unwrap().contains("协议不匹配"));
    }
    assert_eq!(run(&[bundle(module)]), [json!(HostReady::CURRENT)]);
}

fn run(lines: &[Value]) -> Vec<Value> {
    let input = lines.iter().map(|v| format!("{v}\n")).collect::<String>();
    let mut out = vec![];
    serve(input.as_bytes(), &mut out).unwrap();
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn panel_layout_is_bounded_and_bar_requires_a_compact_alternative() {
    for (node, valid) in [
        (
            "ui.Grid({columns:3,minCell:96,children:ui.Wrap({gap:4})})",
            true,
        ),
        ("ui.Grid({columns:13})", false),
        ("ui.Grid({})", false),
        (
            "ui.Stack({clip:true,padding:8,children:ui.Scroll({height:135})})",
            true,
        ),
        ("ui.Scroll({})", false),
        ("ui.Column({maxWidth:100,minWidth:150})", false),
        ("ui.Label({align:'start'})", false),
    ] {
        let module =
            format!("export default ({{ui,surface}})=>surface==='bar'?ui.Label({{}}):{node}");
        let frames = run(&[bundle(module), request("init", "bar", 0)]);
        assert_eq!(frames[1].get("error").is_none(), valid, "{node} {frames:?}");
    }
    let bad = run(&[
        json!({"protocol":ExtensionProtocol::CURRENT,"module":"export default ({ui})=>ui.Grid({columns:1})"}),
        request("init", "bar", 0),
    ]);
    assert_eq!(bad[1]["file"], "bar");
    assert!(bad[1]["error"].as_str().unwrap().contains("顶栏"));
}

#[test]
fn keyed_rows_require_unique_local_keys_and_compatible_bindings() {
    for (node, valid) in [
        (
            "ui.List({keyed:true,children:[ui.Label({rowKey:'a'}),ui.Label({rowKey:'b'})]})",
            true,
        ),
        (
            "ui.List({keyed:true,children:[ui.Label({rowKey:'a'}),ui.Label({rowKey:'a'})]})",
            false,
        ),
        ("ui.List({keyed:true,children:ui.Label({})})", false),
        ("ui.Label({rowKey:'a'})", false),
        ("ui.Label({bind:'mediaProgress'})", false),
        ("ui.Label({bind:'mediaTime'})", true),
        ("ui.Label({bind:'unknown'})", false),
    ] {
        let module = format!(
            "export default ({{ui,subscribe,surface}})=>{{subscribe('media.info');return surface==='bar'?ui.Label({{}}):{node}}}"
        );
        let frames = run(&[bundle(module), request("init", "bar", 0)]);
        assert_eq!(frames[1].get("error").is_none(), valid, "{node} {frames:?}");
        if valid {
            assert_eq!(frames[1]["subscriptions"]["media_info"], true);
        }
    }
}

#[test]
fn button_dispatch_once_then_all_views_read_committed_state() {
    let code = r#"
        export default function Widget({ui, event,button,surface,request,state}) {
            state.n ??= 0;
            if(event==="button") state.n += button;
            return ui.Row({children:[
                ui.Label({children:state.n}),
                ui.Button({action:"center",children:"First"}),
                ui.Column({children:ui.Button({onPress:()=>{state.n++;request(surface==="popup"?"sidebar":"popup")},children:"Add"})})
            ]})
        }
    "#;
    let reply = run(&[
        bundle(code),
        request("init", "bar", 0),
        request("button", "popup", 2),
        request("tick", "bar", 0),
        request("button", "sidebar", 2),
    ]);
    assert_eq!(reply.len(), 5, "{reply:?}");
    for surface in ["bar", "popup", "sidebar"] {
        for (i, count) in [(1, "0"), (2, "3"), (3, "3"), (4, "6")] {
            assert_eq!(
                reply[i][surface][0]["children"][0]["text"], count,
                "{reply:?}"
            );
        }
    }
    assert_eq!(reply[2]["action"], "sidebar");
    assert_eq!(reply[4]["action"], "popup");
}

#[test]
fn fresh_realm_with_no_host_apis() {
    let code = r#"export default ({ui}) => {
        globalThis.count = (globalThis.count ?? 0)+1;
        return ui.Label({children:[typeof process,typeof require,typeof fetch,typeof std,typeof os,count].join(',')})
    }"#;
    let reply = run(&[
        bundle(code),
        request("init", "bar", 0),
        request("tick", "bar", 0),
    ]);
    assert_eq!(reply.len(), 3, "{reply:?}");
    assert_eq!(
        reply[1]["bar"][0]["text"],
        "undefined,undefined,undefined,undefined,undefined,1"
    );
    assert_eq!(reply[2], reply[1]);
}

#[test]
fn bounds_and_node_categories_are_enforced() {
    for body in [
        "return ui.Icon({name:'nope'})",
        "return ui.Button({action:'run'})",
        "return ui.Row({gap:17})",
        "return ui.Label({foreground:'red'})",
        "return ui.Progress({value:101})",
        "let node=ui.Label({});for(let i=0;i<7;i++)node=ui.Row({children:node});return node",
        "return ui.Label({children:ui.Button({})})",
        "return ui.Label({children:'x'.repeat(1025)})",
        "return Array(129).fill(ui.Label({}))",
        "return Array(100).fill(ui.Label({children:'x'.repeat(800)}))",
        "return Promise.resolve(ui.Row({}))",
        "state.x='x'.repeat(5000);return ui.Row({})",
        "state.x=state;return ui.Row({})",
        "state.x='x'.repeat(8*1024*1024);return ui.Row({})",
        "while(true){}",
    ] {
        let module = format!("export default function Widget({{state,ui}}){{ {body} }}");
        let reply = run(&[bundle(module), request("tick", "popup", 0)]);
        assert_eq!(reply.len(), 2, "{body}: {reply:?}");
        assert_eq!(reply[1]["file"], "popup", "{body}: {reply:?}");
        if body.starts_with("while") {
            assert!(reply[1]["error"].as_str().unwrap().contains("超时"))
        }
    }
}

#[test]
fn only_a_bounded_module_can_initialize_the_host() {
    for input in [
        json!({"protocol":ExtensionProtocol::CURRENT,"module":""}),
        json!({"protocol":ExtensionProtocol::CURRENT,"module":" ".repeat(256*1024+1)}),
        json!({"protocol":ExtensionProtocol::CURRENT,"module":" ".repeat(MAX_LINE)}),
        json!({"protocol":ExtensionProtocol::CURRENT,"module":"export default 1","extra":true}),
    ] {
        let reply = run(&[input]);
        assert_eq!(reply.len(), 1);
        assert!(reply[0].get("error").is_some());
    }
    let reply = run(&[
        json!({"protocol":ExtensionProtocol::CURRENT,"module":"export default ({ui})=>ui.Button({children:'X'})"}),
        request("button", "bar", 0),
        request("button", "bar", 1),
    ]);
    assert_eq!(reply.len(), 2);
    assert!(reply[1].get("error").is_some());
}

#[test]
fn no_commit_when_a_secondary_surface_fails() {
    let mut engine=runtime::Engine::extension("export default ({state,ui,surface,data})=>{if(surface==='popup')return ui.Progress({value:data.percent});state.n=(state.n??0)+1;return ui.Label({children:state.n})}".into());
    let mut invalid = request("tick", "bar", 0);
    invalid["data"]["percent"] = json!(101);
    let failure = engine
        .render(serde_json::from_value(invalid).unwrap())
        .unwrap_err();
    assert_eq!(failure.file, Surface::Popup);
    let good = engine
        .render(serde_json::from_value(request("tick", "bar", 0)).unwrap())
        .unwrap();
    let view: Value = serde_json::from_str(&good).unwrap();
    assert_eq!(view["bar"][0]["text"], "1");
}

#[test]
fn settings_are_frozen_typed_and_optional() {
    let code = r#"
        export default ({ settings,ui }) => {
            if (!Object.isFrozen(settings)) throw Error("mutable settings");
            if ("target" in settings && typeof settings.target !== "number") throw Error("bad target");
            return ui.Label({children:settings.target??1})
        }
    "#;
    let mut update = request("render", "bar", 0);
    update["settings"] = json!({"target":12});
    let reply = run(&[bundle(code), request("init", "bar", 0), update]);
    assert_eq!(reply[1]["bar"][0]["text"], "1");
    assert_eq!(reply[2]["bar"][0]["text"], "12");
    for assignment in ["ctx.settings.target = 9", "ctx.settings = {}"] {
        let code = format!(
            "export default function Widget(ctx){{ {assignment}; return ctx.ui.Row({{}}) }}"
        );
        let reply = run(&[bundle(code), request("init", "bar", 0)]);
        assert!(reply[1].get("error").is_some(), "{reply:?}");
    }
}

#[test]
fn extension_module_uses_shared_state_and_isolated_views() {
    let mut engine = runtime::Engine::extension(
        r#"
        export default function Counter({ui, state, surface}) {
            if (surface === "popup")
                return ui.Button({children: "+", onPress: () => {state.n = (state.n ?? 0)+1}});
            return ui.Label({children: state.n ?? 0});
        }
    "#
        .into(),
    );
    let render = |engine: &mut runtime::Engine, event, surface, button| -> Value {
        let req = serde_json::from_value(request(event, surface, button)).unwrap();
        serde_json::from_str(&engine.render(req).unwrap()).unwrap()
    };
    assert_eq!(render(&mut engine, "init", "bar", 0)["bar"][0]["text"], "0");
    let frame = render(&mut engine, "button", "popup", 1);
    assert_eq!(frame["bar"][0]["text"], "1");
    assert_eq!(frame["sidebar"][0]["text"], "1");
}

#[test]
fn extension_preview_rejects_unexpected_fields_and_never_issues_actions() {
    let module = "export default function Widget({ui, request}) { request('overview'); return ui.Label({children:'preview'}) }";
    let invalid = run(&[
        json!({"protocol":ExtensionProtocol::CURRENT,"module":module,"data":{"title":"private"}}),
    ]);
    assert!(invalid[0].get("error").is_some());
    let valid = run(&[bundle(module), request("init", "bar", 0)]);
    assert_eq!(valid[1]["bar"][0]["text"], "preview");
    assert!(valid[1].get("action").is_none());
}

#[test]
fn media_requests_require_a_gesture_and_share_the_action_budget() {
    let code = r#"
        export default function Player({ui, event, controlMedia, request}) {
            if(event !== "button") controlMedia("previous");
            return ui.Row({children:[
                ui.Button({children:"Pause", onPress:()=>controlMedia("toggle")}),
                ui.Button({children:"Both", onPress:()=>{request("center");controlMedia("next")}}),
                ui.Button({children:"Invalid", onPress:()=>controlMedia("open")})
            ]});
        }"#;
    let frames = run(&[
        bundle(code),
        request("init", "bar", 0),
        request("tick", "bar", 0),
        request("button", "popup", 1),
        request("button", "sidebar", 2),
    ]);
    assert!(frames[1].get("media_command").is_none());
    assert!(frames[2].get("media_command").is_none());
    assert_eq!(frames[3]["media_command"], "toggle");
    assert!(frames[4]["error"].as_str().unwrap().contains("一次手势"));
    let invalid = run(&[bundle(code), request("button", "popup", 3)]);
    assert!(
        invalid[1]["error"]
            .as_str()
            .unwrap()
            .contains("未知媒体指令")
    );
}

#[test]
fn icon_button_needs_a_known_glyph_and_a_spoken_name() {
    for props in [
        "icon:'play'",
        "icon:'pause',children:'  '",
        "icon:'unknown',children:'play'",
    ] {
        let code = format!("export default ({{ui}}) => ui.Button({{{props}}})");
        let frames = run(&[bundle(code), request("init", "bar", 0)]);
        assert!(frames[1].get("error").is_some(), "{props}");
    }
}

#[test]
fn subscriptions_restore_only_valid_state_and_never_grant_actions() {
    let module = r#"export default ({ui, subscribe, event, state, controlMedia, request}) => {
        subscribe("media");
        subscribe("visibility", "media");
        request("center");
        controlMedia("toggle");
        if (event !== "render") state.n++;
        return ui.Label({children: state.n})
    }"#;
    let mut resume = request("resume", "bar", 0);
    resume["capture"] = json!(true);
    resume["restore"] = json!({"n": 40});
    let mut oversized = resume.clone();
    oversized["restore"]["extra"] = json!("a".repeat(4096));
    let results = run(&[
        bundle(module),
        resume,
        request("media", "bar", 0),
        request("visibility", "bar", 0),
        request("resume", "bar", 0),
    ]);
    for (i, n) in [(1, "41"), (2, "42"), (3, "43")] {
        let frame = &results[i];
        assert_eq!(
            frame["subscriptions"],
            json!({"media":true,"visibility":true,"tick":false,"desktop":false,"services":false})
        );
        assert!(frame.get("action").is_none() && frame.get("media_command").is_none());
        for surface in ["bar", "popup", "sidebar"] {
            assert_eq!(frame[surface][0]["text"], n);
        }
    }
    assert_eq!(results[1]["checkpoint"], json!({"n":41}));
    assert!(results[2].get("checkpoint").is_none());
    assert!(results[4]["error"].is_string());
    let rejected = run(&[bundle(module), oversized]);
    assert!(rejected[1]["error"].is_string());
    let invalid = run(&[
        json!({"protocol":ExtensionProtocol::CURRENT,"module":"export default ({subscribe})=>subscribe('other')"}),
        request("init", "bar", 0),
    ]);
    assert!(invalid[1]["error"].as_str().unwrap().contains("未知订阅"));
}

#[test]
fn named_buttons_follow_the_view_and_stale_gestures_are_inert() {
    let code = r#"export default ({ui, buttonId, data, event, state, request}) => {
        if (event === "button") state.last = buttonId;
        return [
            ui.Label({children: state.last ?? "none"}),
            !state.hidden && ui.Button({id:"previous", children:"Back", onPress:()=>{state.hidden = true}}),
            ui.Button({id:"toggle", children:"Play", onPress:()=>request(data.buttonId === "toggle" ? "center":"popup")})
        ]
    }"#;
    let click = |id: &str| {
        let mut req = request("button", "popup", 0);
        req["buttonId"] = json!(id);
        req
    };
    let frames = run(&[
        bundle(code),
        request("init", "bar", 0),
        click("previous"),
        click("previous"),
        click("toggle"),
        request("button", "sidebar", 1),
    ]);
    assert_eq!(frames.len(), 6, "{frames:?}");
    assert_eq!(frames[3]["bar"][0]["text"], "previous");
    assert!(frames[3].get("action").is_none());
    for frame in &frames[4..] {
        assert_eq!(frame["action"], "center");
        assert_eq!(frame["popup"][0]["text"], "toggle");
    }
    for id in ["invalid id", "toggle"] {
        let code = format!(
            r#"export default ({{ui}})=>[ui.Button({{id:"{id}"}}),ui.Button({{id:"toggle"}})]"#
        );
        let frames = run(&[bundle(code), request("init", "bar", 0)]);
        assert!(frames[1]["error"].is_string());
    }
}

#[test]
fn slider_commits_once_and_cannot_trigger_actions_or_retarget() {
    let code = r#"
        export default function Widget({ui,surface,state,slider,data,request,controlMedia}) {
            if (surface==="bar") return ui.Label({children:state.calls ?? 0})
            return ui.Slider({id:"level",label:"Level",value:state.value ?? 10,disabled:!!state.calls,onChange:v=>{
                if (data.slider !== slider || !Object.isFrozen(slider) || slider.value!==v) throw Error("slider");
                state.calls = (state.calls ?? 0)+1
                state.value=v
                request("center")
                controlMedia("next")
            }})
        }
    "#;
    let change = |id: &str, value: u8| {
        let mut req = request("slider", "popup", 0);
        req["slider"] = json!({"id":id,"value":value});
        req
    };
    let frames = run(&[
        bundle(code),
        request("init", "bar", 0),
        change("gone", 30),
        change("level", 100),
        change("level", 0),
        change("level", 101),
    ]);
    assert_eq!(frames[2]["bar"][0]["text"], "0");
    for frame in &frames[3..5] {
        assert_eq!(frame["bar"][0]["text"], "1");
        assert_eq!(frame["popup"], frame["sidebar"]);
        assert_eq!(frame["popup"][0]["value"], 100);
        assert!(frame.get("action").is_none() && frame.get("media_command").is_none());
    }
    assert!(frames[5]["error"].is_string());
}

#[test]
fn desktop_and_media_receipts_are_read_only_and_not_gestures() {
    let code = r#"export default ({ui,subscribe,data,request,controlMedia})=>{
        subscribe("desktop");
        const {desktop,mediaResult}=data;
        if (![desktop,desktop.active,desktop.workspaces,desktop.workspaces[0],mediaResult,mediaResult.command].every(Object.isFrozen)) throw Error("mutable");
        request("overview");controlMedia("next");
        return ui.Label({children:desktop.workspaces[0].name+mediaResult.status})
    }"#;
    let mut input = request("desktop", "bar", 0);
    input["data"] = json!({"desktop":{"active":{"rows":1},"workspaces":[{"name":"two"}]},"mediaResult":{"status":"stale","command":{"volume":14}}});
    let out = run(&[bundle(code), input]);
    assert_eq!(out[1]["bar"][0]["text"], "twostale");
    assert_eq!(out[1]["subscriptions"]["desktop"], true);
    assert!(out[1].get("action").is_none() && out[1].get("media_command").is_none());
}

#[test]
fn only_a_slider_handler_can_commit_its_own_media_value() {
    let mut input = request("slider", "popup", 0);
    input["slider"] = json!({"id":"level","value":45});
    for (body, expected) in [
        ("controlMedia('seek',v)", json!({"seek":45})),
        ("controlMedia('volume',v)", json!({"volume":45})),
        ("controlMedia('next')", Value::Null),
        ("controlMedia('volume',99)", json!("error")),
        (
            "controlMedia('volume',v); controlMedia('seek',v)",
            json!("error"),
        ),
    ] {
        let code = format!(
            "export default ({{ui,surface,controlMedia}})=>{{controlMedia('seek',45);return surface==='bar'?ui.Label({{children:'ok'}}):ui.Slider({{id:'level',label:'level',value:0,onChange:v=>{{{body}}}}})}}"
        );
        let out = run(&[
            bundle(code),
            request("init", "bar", 0),
            request("click", "bar", 0),
            input.clone(),
        ]);
        assert_eq!(out[2]["media_command"], Value::Null);
        if expected == "error" {
            assert!(out[3]["error"].is_string(), "{out:?}");
        } else {
            assert_eq!(out[3]["media_command"], expected, "{out:?}");
        }
    }
}

#[test]
fn panel_controls_require_bounded_accessible_inputs_and_host_artwork() {
    for node in [
        "ui.Cover({src:'file:///image.jpg'})",
        "ui.Slider({id:'level',label:' ',value:0,disabled:true})",
        "ui.Slider({id:'level',label:'Level',value:100})",
        "ui.Slider({id:'level',label:'Level',value:101,disabled:true})",
        "ui.Slider({label:'Level',value:10,disabled:true})",
        "[ui.Slider({id:'level',label:'Level',value:10,disabled:true}),ui.Button({id:'level',children:'press'})]",
    ] {
        let code = format!(
            "export default ({{ui,surface}})=>surface==='bar'?ui.Label({{children:'ok'}}):{node}"
        );
        let frames = run(&[bundle(code), request("init", "bar", 0)]);
        assert_eq!(frames[1]["file"], "popup", "{node}: {frames:?}");
    }
    let frames = run(&[
        json!({"protocol":ExtensionProtocol::CURRENT,"module":"export default ({ui})=>ui.Cover({})"}),
        request("init", "bar", 0),
    ]);
    assert_eq!(frames[1]["file"], "bar");
}

#[test]
fn named_panels_resolve_in_the_current_instance_and_share_the_action_budget() {
    let code = r#"export default function Widget({ui, surface, togglePanel, controlMedia, event}) {
        if (surface === "bar") {
            if (event === "tick") togglePanel("side")
            return ui.Button({children:"Open", onPress:()=>togglePanel("player")})
        }
        const popup = surface === "popup"
        return ui.Panel({id:popup?"player":"side", anchor:popup?"start":undefined,
            children:ui.Button({children:"Switch",onPress:()=>{
                togglePanel("side")
                if(!popup)controlMedia("next")
            }})})
    }"#;
    let out = run(&[
        bundle(code),
        request("init", "bar", 0),
        request("tick", "bar", 0),
        request("button", "bar", 1),
        request("button", "popup", 1),
        request("button", "sidebar", 1),
    ]);
    assert_eq!(out.len(), 6, "{out:?}");
    assert_eq!(
        out[1]["panels"]["popup"],
        json!({"id":"player","anchor":"start"})
    );
    assert_eq!(out[1]["panels"]["sidebar"]["anchor"], "end");
    assert!(out[2].get("action").is_none());
    assert_eq!(out[3]["action"], "popup");
    assert_eq!(out[4]["action"], "sidebar");
    assert!(out[5]["error"].as_str().unwrap().contains("一个动作"));
}

#[test]
fn rejects_ambiguous_nested_empty_and_unknown_panels() {
    for node in [
        "ui.Panel({id:'repeat',children:label})",
        "ui.Panel({id:'wrong name',children:label})",
        "ui.Panel({id:surface})",
        "ui.Panel({id:surface,anchor:'center',children:label})",
        "ui.Panel({id:surface,anchor:'screen',children:label})",
        "ui.Column({children:ui.Panel({id:surface,children:label})})",
        "ui.Panel({id:surface,children:label,owner:42})",
    ] {
        let module = format!(
            "export default ({{surface,ui}})=>{{const label=ui.Label({{children:'test'}});return surface==='bar'?label:{node}}}"
        );
        let out = run(&[bundle(module), request("init", "bar", 0)]);
        assert!(out[1].get("error").is_some(), "{node} {out:?}");
    }
    let module = "export default ({ui,togglePanel})=>ui.Button({children:'open',onPress:()=>togglePanel('missing')})";
    let out = run(&[
        bundle(module),
        request("init", "bar", 0),
        request("button", "bar", 1),
    ]);
    assert!(out[2]["error"].as_str().unwrap().contains("未声明"));
}

#[test]
fn named_root_changes_do_not_retarget_identically_named_controls() {
    let code = r#"export default ({surface,ui,request,state})=>{
        if(surface==="bar") return ui.Label({children:state.n??0});
        if(surface==="sidebar") return null;
        return ui.Panel({id:"new",children:[
            ui.Slider({id:"volume",value:10,label:"value",onChange:v=>state.n=v}),
            ui.Button({id:"play",onPress:()=>{state.n=1;request("center")},children:"Play"})
        ]});
    }"#;
    let mut click = request("button", "popup", 1);
    click["expectedPanel"] = json!("old");
    let mut change = request("slider", "popup", 0);
    change["expectedPanel"] = json!("old");
    change["slider"] = json!({"id":"volume","value":55});
    let out = run(&[bundle(code), request("init", "bar", 0), click, change]);
    assert_eq!(out.len(), 4, "{out:?}");
    for frame in &out[2..] {
        assert_eq!(frame["bar"][0]["text"], "0");
        assert!(frame.get("action").is_none());
    }
}

#[test]
fn service_events_are_read_only_and_controls_require_gestures() {
    let code = r#"export default ({ui,data,subscribe,event,controlService,request})=>{
        subscribe("services");
        if(data.services && ![data.services,data.services[0],data.services[0].items,data.services[0].items[0]].every(Object.isFrozen))throw Error("mutable")
        if(event==="services")controlService("output",3);
        return ui.Row({children:[
            ui.Button({children:"Output",onPress:()=>controlService("output",2)}),
            ui.Button({children:"Both",onPress:()=>{request("center");controlService("mute",1,true)}})
        ]})
    }"#;
    let mut input = request("services", "bar", 0);
    input["data"] = json!({"services":[{"domain":"audio","items":[{"id":1}]}]});
    let reply = run(&[
        bundle(code),
        input,
        request("button", "popup", 1),
        request("button", "popup", 2),
    ]);
    assert_eq!(reply[1]["subscriptions"]["services"], true, "{reply:?}");
    assert!(reply[1].get("service_command").is_none());
    assert_eq!(reply[2]["service_command"], json!({"output":2}));
    assert!(reply[3]["error"].as_str().unwrap().contains("一次手势"));
}

#[test]
fn service_level_uses_the_original_gesture_only() {
    let mut input = request("slider", "popup", 0);
    input["slider"] = json!({"id":"level","value":45});
    for (body, expected) in [
        ("controlService('level',7,v)", json!({"level":[7,45]})),
        ("controlService('output',7)", Value::Null),
        ("controlService('level',7,99)", json!("error")),
        (
            "controlService('level',7,v);controlMedia('seek',v)",
            json!("error"),
        ),
    ] {
        let code = format!(
            "export default ({{ui,surface,controlMedia,controlService}})=>surface==='bar'?ui.Label({{children:'ok'}}):ui.Slider({{id:'level',label:'level',value:0,onChange:v=>{{{body}}}}})"
        );
        let out = run(&[bundle(code), request("init", "bar", 0), input.clone()]);
        if expected == "error" {
            assert!(out[2]["error"].is_string(), "{out:?}");
        } else {
            assert_eq!(out[2]["service_command"], expected, "{out:?}");
        }
    }
}

#[test]
fn images_must_be_declared_and_have_an_accessible_name() {
    for (src, alt, valid) in [
        ("assets/a.png", "logo", true),
        ("assets/a.png", "", false),
        ("assets/b.png", "logo", false),
        ("../a.png", "logo", false),
    ] {
        let code = format!(
            "export default ({{ui,surface}})=>surface==='bar'?ui.Label({{}}):ui.Image({{src:'{src}',alt:'{alt}'}})"
        );
        let frames = run(&[
            json!({"protocol":ExtensionProtocol::CURRENT,"module":code,"assets":["assets/a.png"]}),
            request("init", "bar", 0),
        ]);
        assert_eq!(frames[1].get("error").is_none(), valid, "{frames:?}");
    }
}

#[test]
fn controls_reuse_button_dispatch_without_writes_on_render_or_disabled_choices() {
    let code = r#"export default ({surface,ui,state,request})=>{
        if(surface==='bar')return ui.Label({children:(state.id??'-')+String(state.on??false)});
        return ui.Column({children:[
          ui.Select({label:'Device',selected:state.id,options:[{id:'a',label:'App'},{id:'b',label:'App',disabled:true}],onChange:id=>{state.id=id;request('center')}}),
          ui.Switch({id:'toggle',label:'On',checked:!!state.on,onChange:v=>{state.on=v}})
        ]})
    }"#;
    let frames = run(&[
        bundle(code),
        request("init", "bar", 0),
        request("button", "popup", 2),
        request("button", "popup", 1),
        request("button", "popup", 3),
        request("render", "bar", 0),
    ]);
    assert_eq!(frames.len(), 6, "{frames:?}");
    for (i, label) in ["-false", "-false", "afalse", "atrue", "atrue"]
        .into_iter()
        .enumerate()
    {
        assert_eq!(frames[i + 1]["bar"][0]["text"], label);
        assert_eq!(
            frames[i + 1]["action"].as_str(),
            (i == 2).then_some("center")
        );
    }
}

#[test]
fn bounded_charts_keep_gaps_and_reject_invalid_samples() {
    for (points, valid) in [
        ("[]", true),
        ("[null,0,0,100,null]", true),
        ("[1]", true),
        ("[101]", false),
        ("[NaN]", false),
        ("[-1]", false),
        ("[1.5]", false),
        ("Array(61).fill(1)", false),
    ] {
        let module = format!(
            "export default ({{ui,subscribe}})=>{{subscribe('system');return ui.Sparkline({{label:'CPU',points:{points}}})}}"
        );
        let frames = run(&[bundle(module), request("init", "bar", 0)]);
        assert_eq!(
            frames[1].get("error").is_none(),
            valid,
            "{points} {frames:?}"
        );
    }
}

#[test]
fn closed_reveal_invalidates_handlers_without_renumbering_following_controls() {
    let module = r#"export default ({ui,surface,request})=>surface==='bar'?ui.Label({}):[
        ui.Reveal({visible:false,children:ui.Button({id:'hidden',onPress:()=>request('center')})}),
        ui.Button({id:'next',onPress:()=>request('popup')})
    ]"#;
    let frames = run(&[
        bundle(module),
        request("init", "bar", 0),
        request("button", "popup", 1),
        request("button", "popup", 2),
    ]);
    assert!(frames[2].get("action").is_none(), "{frames:?}");
    assert_eq!(frames[3]["action"], "popup", "{frames:?}");
}

#[test]
fn excessive_recursion_is_a_script_error() {
    let module = "export default function run(){return 1+run()}";
    let frames = run(&[bundle(module), request("init", "bar", 0)]);
    assert_eq!(frames[1]["file"], "bar");
    assert!(frames[1]["error"].is_string(), "{frames:?}");
}

#[test]
fn classes_are_resolved_before_widget_validation() {
    let module = r##"export default ({ui,surface})=>surface==="bar"?
        ui.Row({class:"gap-1", children:ui.Label({children:"ok"})}):
        ui.Column({class:"p-1 p-2.5 m-1 gap-3 items-end justify-between rounded-xl bg-inset overflow-hidden min-w-16 w-24 max-w-32 h-20",
            classList:{"bg-accent gap-4":true,"bg-cover-accent":false},gap:0,
            children:[ui.Label({class:"text-muted",classList:{"text-warning":true},children:"1"}),
                ui.Label({class:"text-primary",foreground:"#112233",children:"2"})]})"##;
    let frames = run(&[bundle(module), request("init", "bar", 0)]);
    let f = &frames[1];
    assert_eq!(f["bar"][0]["style"]["gap"], 4, "{f}");
    for view in ["popup", "sidebar"] {
        let node = &f[view][0];
        assert_eq!(
            node["layout"],
            json!({"width":96,"height":80,"minWidth":64,"maxWidth":128,"padding":10,"margin":4,"clip":true,"align":"end","justify":"between"})
        );
        assert_eq!(node["style"]["gap"], 0);
        assert_eq!(node["style"]["radius"], 12);
        assert_eq!(node["fill"], "accent");
        assert_eq!(node["children"][0]["tone"], "warning");
        assert!(node["children"][1]["tone"].is_null());
        assert_eq!(node["children"][1]["style"]["foreground"], "#112233");
        assert!(node.get("class").is_none() && node.get("classList").is_none());
    }
}

#[test]
fn class_inputs_cannot_extend_layout_or_bar_capabilities() {
    for (props, diagnostic) in [
        ("class:'p-1'", "顶栏"),
        ("class:'hover:p-1'", "hover:p-1"),
        ("class:'w-[30000px]'", "w-[30000px]"),
        ("class:'__proto__'", "__proto__"),
        ("class:'gap-5'", "gap-5"),
        ("class:'gap-2 '.repeat(33)", "32"),
        ("class:' '.repeat(513)", "512"),
        ("class:42", "class"),
        ("classList:[]", "classList"),
        ("classList:{'p-1':1}", "布尔"),
        ("classList:{'unknown':false}", "unknown"),
    ] {
        let module = format!("export default ({{ui}})=>ui.Row({{{props}}})");
        let frames = run(&[bundle(module), request("init", "bar", 0)]);
        assert!(
            frames[1]["error"]
                .as_str()
                .is_some_and(|s| s.contains(diagnostic)),
            "{props} {frames:?}"
        );
    }
}

#[test]
fn later_spacing_shorthands_reset_axes_and_inline_axes_win() {
    let module = r#"export default ({ui,surface})=>surface==="bar"?ui.Label({}):ui.Row({
        class:"px-3 p-2 py-1 mx-4 my-5 m-0 hover:bg-raised",
        classList:{"focus-within:bg-inset":true, "mx-2":true},
        paddingX:0, margin:5,
        children:[
            ui.Heading({children:"Title",class:"text-2xl font-normal",fontSize:20}),
            ui.Label({class:"px-3 p-2 py-0 mx-4 my-5 m-1 text-sm"}),
        ]
    })"#;
    let frames = run(&[bundle(module), request("init", "bar", 0)]);
    let node = &frames[1]["popup"][0];
    assert_eq!(
        node["layout"],
        json!({
            "padding":8,"paddingX":0,"paddingY":4,"margin":5,
            "hoverFill":"raised","focusWithinFill":"inset"
        }),
        "{frames:?}"
    );
    assert_eq!(
        node["children"][0]["layout"],
        json!({"fontSize":20,"fontWeight":400})
    );
    assert_eq!(
        node["children"][1]["layout"],
        json!({"padding":8,"paddingY":0,"margin":4,"fontSize":14})
    );
}

#[test]
fn reject_out_of_range_or_unsupported_presentation_at_the_host_boundary() {
    for node in [
        "ui.Label({paddingY:49})",
        "ui.Column({marginX:49})",
        "ui.Label({fontSize:11})",
        "ui.Label({fontSize:25})",
        "ui.Heading({fontWeight:550})",
        "ui.Row({class:'font-bold'})",
        "ui.Label({class:'focus-within:bg-panel'})",
        "ui.Button({children:'B',class:'hover:bg-panel',onPress(){}})",
        "ui.Column({class:'active:bg-panel'})",
        "ui.Row({hoverFill:'unknown'})",
    ] {
        let module =
            format!("export default ({{ui,surface}})=>surface==='bar'?ui.Label({{}}):{node}");
        let frames = run(&[bundle(module), request("init", "bar", 0)]);
        assert_eq!(frames[1]["file"], "popup", "{node} {frames:?}");
    }
}
