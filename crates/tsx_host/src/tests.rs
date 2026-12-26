use super::*;
use serde_json::{Value, json};

fn request(event: &str, surface: &str, button: u16) -> Value {
    json!({"event":event,"surface":surface,"button":button,"data":{"clock":"09:41","percent":72}})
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
fn check_compiles_all_files_without_running_any_script() {
    let bomb = "throw Error('must not run'); export default function Widget(){while(true) {}}";
    let result = run(&[
        json!({"bar":bomb,"popup":bomb,"sidebar":bomb,"check":true}),
        request("tick", "bar", 0),
    ]);
    assert_eq!(result, vec![json!({"ready":true})]);
    let invalid = run(&[json!({"bar":bomb,"check":true,"sidebar":"// 中文\nconst = 1"})]);
    assert_eq!(invalid[0]["file"], "sidebar");
    assert_eq!(invalid[0]["line"], 2);
    assert_eq!(invalid[0]["column"], 7);
}

#[test]
fn rejects_imports_and_invalid_widget_declarations() {
    for code in [
        "import 'fs'; export default () => <Row/>",
        "import type {User} from 'pkg'; export default () => <Row/>",
        "export default () => import('net')",
        "import X = require('fs'); export default () => <Row/>",
        "type X = import('fs').X; export default () => <Row/>",
        "export default () => require('fs')",
        "export default async function Widget(){return <Row/>}",
        "export const Widget = () => <Row/>",
        "export default () => <Button action='popup' onPress={()=>{}}/>",
        "export default () => <Label name='clock'/>",
        "export default () => <Unknown/>",
    ] {
        let reply = run(&[json!({"check":true,"popup":code})]);
        assert_eq!(reply[0]["file"], "popup", "{code}: {reply:?}");
        assert!(reply[0]["error"].as_str().is_some_and(|s| !s.is_empty()));
    }
}

#[test]
fn composes_all_nodes_and_only_emits_action_on_user_input() {
    let code = r##"
        const Title = ({value}: {value: string}) => <Heading>Time: {value}</Heading>;
        export default function Widget({data,request,event}: WidgetContext) {
            if (event==="right") request("sidebar");
            if (event==="tick") request("launcher");
            const style = {radius:3, foreground:"#112233"};
            return <Column {...style} gap={4} background="#FFFFFF">
                <Title value={data.clock}/>
                <Row><Icon name="clock"/><Label>{data.clock}</Label></Row>
                <Divider/><Progress value={35}/><Progress/>
                <List>{["popup","launcher"].map(action => <Button action={action}>{action}</Button>)}</List>
            </Column>
        }
    "##;
    let reply = run(&[
        json!({"bar":code}),
        request("tick", "bar", 0),
        request("right", "bar", 0),
        request("button", "bar", 2),
    ]);
    assert_eq!(reply.len(), 4, "{reply:?}");
    let node = &reply[1]["bar"][0];
    assert_eq!(
        node["style"],
        json!({"radius":3,"foreground":"#112233","background":"#FFFFFF","gap":4})
    );
    assert_eq!(node["children"][0]["text"], "Time: 09:41");
    assert_eq!(node["children"][1]["children"][0]["text"], "clock");
    assert_eq!(node["children"][3]["text"], "35");
    assert!(node["children"][4].get("text").is_none());
    assert!(reply[1].get("action").is_none());
    assert_eq!(reply[2]["action"], "sidebar");
    assert_eq!(reply[3]["action"], "launcher");
}

#[test]
fn button_dispatch_once_then_all_views_read_committed_state() {
    let code = r#"
        export default function Widget({event,button,surface,request,state}: WidgetContext<{n?:number}>) {
            state.n ??= 0;
            if(event==="button") state.n += button;
            return <Row>
                <Label>{state.n}</Label>
                <Button action="center">First</Button>
                <Column><Button onPress={()=>{state.n++; request(surface==="popup"?"sidebar":"popup")}}>Add</Button></Column>
            </Row>
        }
    "#;
    let reply = run(&[
        json!({"bar":code,"popup":code,"sidebar":code}),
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
    let code = r#"export default () => {
        globalThis.count = (globalThis.count ?? 0)+1;
        return <Label>{[typeof process,typeof require,typeof fetch,typeof std,typeof os,count].join(',')}</Label>
    }"#;
    let reply = run(&[
        json!({"bar":code}),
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
        "return <Icon name='nope'/>",
        "return <Button action='run'/>",
        "return <Row gap={17}/>",
        "return <Label foreground='red'/>",
        "return <Progress value={101}/>",
        "return <Column><Row><Row><Row><Row><Row><Row/></Row></Row></Row></Row></Row></Column>",
        "return <Label><Button/></Label>",
        "return <Label>{'x'.repeat(1025)}</Label>",
        "return Array(129).fill(<Label/>)",
        "return Array(100).fill(<Label>{'x'.repeat(800)}</Label>)",
        "return Promise.resolve(<Row/>)",
        "state.x='x'.repeat(5000);return <Row/>",
        "state.x=state;return <Row/>",
        "state.x='x'.repeat(8*1024*1024); return <Row/>",
        "while(true){}",
    ] {
        let code = format!("export default function Widget({{state}}){{ {body} }}");
        let reply = run(&[json!({"popup":code}), request("tick", "bar", 0)]);
        assert_eq!(reply.len(), 2, "{body}: {reply:?}");
        assert_eq!(reply[1]["file"], "popup", "{body}: {reply:?}");
        if body.starts_with("while") {
            assert!(reply[1]["error"].as_str().unwrap().contains("超时"));
        }
    }
}

#[test]
fn compiler_diagnostic_keeps_original_coordinates() {
    let reply = run(&[json!({"check":true,"popup":"export default () =>\n  <Unknown/>"})]);
    assert_eq!(reply[0]["file"], "popup");
    assert_eq!(reply[0]["line"], 2);
    assert_eq!(reply[0]["column"], 4);
    let unicode = run(&[json!({"check":true,"bar":"export default () =>\n/*🌊*/ <Unknown/>"})]);
    assert_eq!(unicode[0]["column"], 9);
    assert!(
        reply[0]["error"].as_str().unwrap().contains("Unknown"),
        "{reply:?}"
    );
}

#[test]
fn oversized_input_and_invalid_events_produce_one_error() {
    let reply = run(&[json!({"bar":" ".repeat(16*1024+1)})]);
    assert_eq!(reply.len(), 1);
    assert_eq!(reply[0]["file"], "bar");
    let reply = run(&[json!({"sidebar":" ".repeat(MAX_LINE)})]);
    assert_eq!(reply.len(), 1);
    assert!(reply[0].get("error").is_some());
    let reply = run(&[
        json!({"bar":"export default () => <Button action='popup'>X</Button>"}),
        request("button", "bar", 0),
        request("button", "bar", 1),
    ]);
    assert_eq!(reply.len(), 2);
    assert!(reply[1].get("error").is_some());
}

#[test]
fn no_commit_when_a_secondary_surface_fails() {
    let mut engine = runtime::Engine::new(Sources {
        bar: "export default ({state})=>{state.n=(state.n??0)+1; return <Label>{state.n}</Label>}"
            .into(),
        popup: "export default ({data})=><Progress value={data.percent}/>".into(),
        ..Default::default()
    })
    .unwrap();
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
        export default ({ settings }: WidgetContext) => {
            if (!Object.isFrozen(settings)) throw Error("mutable settings");
            if ("target" in settings && typeof settings.target !== "number") throw Error("bad target");
            return <Label>{settings.target ?? 1}</Label>
        }
    "#;
    let mut update = request("render", "bar", 0);
    update["settings"] = json!({"target":12});
    let reply = run(&[json!({"bar":code}), request("init", "bar", 0), update]);
    assert_eq!(reply[1]["bar"][0]["text"], "1");
    assert_eq!(reply[2]["bar"][0]["text"], "12");
    for assignment in ["ctx.settings.target = 9", "ctx.settings = {}"] {
        let code = format!("export default function Widget(ctx){{ {assignment}; return <Row/> }}");
        let reply = run(&[json!({"bar":code}), request("init", "bar", 0)]);
        assert!(reply[1].get("error").is_some(), "{reply:?}");
    }
}

#[test]
fn pulse_uses_live_instance_settings_without_resetting_or_replaying_clicks() {
    use lattide_config::{Config, DEFAULT, Widget, WidgetValue};
    let mut c = Config::parse(DEFAULT).unwrap();
    let id = c
        .import_custom(include_str!("../../../docs/widgets/pulse.toml"))
        .unwrap();
    let widget = Widget::Custom(id);
    let p = c.custom(id).unwrap().tsx.as_ref().unwrap();
    let files = json!({"bar":p.bar, "popup":p.popup, "sidebar":p.sidebar});
    let input = |c: &Config, event, surface, button| {
        let mut req = request(event, surface, button);
        req["settings"] = json!(c.setting_values(widget));
        req
    };
    let init = input(&c, "init", "bar", 0);
    let add = input(&c, "button", "popup", 1);
    for (key, value) in [
        ("accent", WidgetValue::Text("#112233".into())),
        ("radius", WidgetValue::Number(0)),
        ("target", WidgetValue::Number(4)),
        ("showClock", WidgetValue::Bool(false)),
        ("icon", WidgetValue::Text("star".into())),
    ] {
        c.set_widget_value(widget, key.into(), value).unwrap();
    }
    let update = input(&c, "render", "bar", 0);
    let add_sidebar = input(&c, "button", "sidebar", 1);
    let reply = run(&[files, init, add, update, add_sidebar]);
    assert_eq!(reply.len(), 5, "{reply:?}");
    let heading = |i: usize| &reply[i]["popup"][0]["children"][0]["text"];
    assert_eq!(heading(1), "今日进度 · 0 / 8");
    assert_eq!(heading(2), "今日进度 · 1 / 8");
    assert_eq!(heading(3), "今日进度 · 1 / 4");
    assert_eq!(heading(4), "今日进度 · 2 / 4");
    assert_eq!(reply[1]["bar"][0]["children"][0]["text"], "09:41");
    let bar = &reply[3]["bar"][0]["children"];
    assert_eq!(bar.as_array().unwrap().len(), 1);
    assert_eq!(bar[0]["text"], "1 / 4");
    assert_eq!(bar[0]["style"]["background"], "#112233");
    assert!(bar[0]["style"].get("radius").is_none() || bar[0]["style"]["radius"] == 0);
    assert_eq!(
        reply[3]["sidebar"][0]["children"][0]["children"][0]["text"],
        "star"
    );
    assert_eq!(reply[3]["sidebar"][0]["children"][2]["text"], "25");
    assert_eq!(reply[4]["sidebar"][0]["children"][3]["text"], "已完成 2 次");
    assert!(reply.iter().all(|frame| frame.get("action").is_none()));
}
