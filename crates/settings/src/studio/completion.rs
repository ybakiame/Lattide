//! Lattide symbols and static imports. The editor owns filtering, UI and keys.
use super::{CodeLanguage, Files};
use ::ui::code_editor::{CodeCompletion as C, CompletionContext};
use lattide_config::WidgetSetting;

pub(super) fn suggest(
    files: &Files,
    settings: &[WidgetSetting],
    ctx: CompletionContext<'_>,
) -> Vec<C> {
    let line = ctx.line_prefix().unwrap_or_default();
    if ctx.language == CodeLanguage::Tsx
        && let Some((statement, value)) = line.rsplit_once(['\'', '"'])
        && statement
            .trim_end()
            .strip_suffix('=')
            .is_some_and(|attr| attr.split_whitespace().next_back() == Some("class"))
    {
        let prefix = value.rsplit(char::is_whitespace).next().unwrap_or_default();
        let start = ctx.column - prefix.encode_utf16().count();
        return lattide_widget_classes::CLASSES
            .iter()
            .filter(|(name, _)| name.starts_with(prefix))
            .map(|(name, (property, value))| {
                C::new(name.clone(), format!("{property} = {value}"))
                    .replace(ctx.line, start, ctx.column)
            })
            .collect();
    }
    let modules = || {
        files.keys().filter(|name| {
            *name != ctx.document && (name.ends_with(".ts") || name.ends_with(".tsx"))
        })
    };
    if let Some((statement, prefix)) = line.rsplit_once(['\'', '"'])
        && matches!(
            statement.split_whitespace().next_back(),
            Some("from" | "import")
        )
    {
        let start = ctx.column - prefix.encode_utf16().count();
        return modules()
            .map(|name| relative(ctx.document, name))
            .filter(|path| path.starts_with(prefix))
            .map(|path| C::new(path, "包内模块路径").replace(ctx.line, start, ctx.column))
            .collect();
    }
    let before = line.strip_suffix(ctx.query).unwrap_or(line);
    let tsx = ctx.language == CodeLanguage::Tsx;
    if tsx && before.ends_with('<') {
        // Include the trigger in the replacement so snippets keep one opening bracket.
        let start = before.encode_utf16().count();
        return tags()
            .into_iter()
            .map(|item| item.replace(ctx.line, start, ctx.column))
            .collect();
    }
    let owner = before.strip_suffix('.').map(|part| {
        part.trim_end_matches('?')
            .rsplit(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap_or_default()
    });
    let mut items = Vec::new();
    let mut member = |group: &str, key: &str, description: &str| {
        if owner == Some(group) {
            items.push(C::new(key.to_owned(), description.to_owned()));
        } else if owner.is_none() {
            items.push(C::new(format!("{group}.{key}"), description.to_owned()));
        }
    };
    for (key, description) in [
        ("clock", "本地时分"),
        ("time", "时间（含秒）"),
        ("date", "日期"),
        ("name", "当前实例名"),
        ("title", "当前窗口 · desktop"),
        ("windows", "窗口数 · desktop"),
        ("workspace", "工作区 · desktop"),
        ("cpu", "CPU · system"),
        ("memory", "内存 · system"),
        ("volume", "音量 · system"),
        ("samples", "系统最近 60 个时间点 · system"),
        ("screen", "本屏工作区、缩放、锚点和面板尺寸"),
        ("media", "媒体标题 · media"),
        ("preview", "工作台和命令行使用模拟数据"),
        ("slider", "当前滑块提交的 id 和 value，其他事件为空"),
        ("player", "当前播放器，可能为空 · media"),
        ("desktop", "工作区与活动窗口布局 · desktop"),
        ("services", "已授权的音频、网络、蓝牙与电源快照"),
        ("serviceResult", "本实例最近一次系统服务动作及结果"),
        ("mediaResult", "本实例最近一次控制回执 · media_control"),
        ("status", "来源状态 · feed"),
        ("percent", "百分比 · feed"),
        ("build", "构建 · feed"),
        ("value", "来源值 · feed"),
        ("detail", "来源详情 · feed"),
        ("state", "内置开关值"),
        ("panel", "当前面板 · popup / sidebar / null"),
    ] {
        member("data", key, description);
    }
    if owner == Some("desktop") {
        return [
            ("workspaces", "工作区列表"),
            ("active", "活动窗口布局，可能为空"),
            ("paused", "暂停布局"),
        ]
        .into_iter()
        .map(|(key, label)| C::new(key, label))
        .collect();
    }
    if owner == Some("serviceResult") {
        return vec![
            C::new("command", "服务指令"),
            C::new("outcome", "执行结果，设备状态以快照为准"),
        ];
    }
    if owner == Some("screen") {
        return [
            "width",
            "height",
            "scalePercent",
            "anchorStart",
            "anchorEnd",
            "panelWidth",
            "popupMaxHeight",
            "sidebarHeight",
        ]
        .into_iter()
        .map(|key| {
            C::new(
                key,
                if key == "scalePercent" {
                    "缩放百分比"
                } else {
                    "本屏逻辑尺寸"
                },
            )
        })
        .collect();
    }
    if owner == Some("mediaResult") {
        return vec![
            C::new("command", "本次媒体指令"),
            C::new("status", "请求处理状态，实际值请读取 player"),
        ];
    }
    if owner == Some("player") {
        return [
            ("title", "歌曲名称"),
            ("artist", "作者"),
            ("playing", "正在播放"),
            ("positionMs", "进度毫秒，可为空"),
            ("durationMs", "时长毫秒，可为空"),
            ("canPrevious", "可切上一曲"),
            ("canToggle", "可播放或暂停"),
            ("canNext", "可切下一曲"),
            ("canSeek", "可拖动进度"),
            ("volume", "播放器独立音量 0–100，可为空 · media_volume"),
            (
                "volumeStatus",
                "ready / inactive / ambiguous / unavailable · media_volume",
            ),
            (
                "defaultOutput",
                "是否使用默认播放设备，可能为空 · media_volume",
            ),
        ]
        .into_iter()
        .map(|(key, label)| C::new(key, label))
        .collect();
    }
    for key in [
        "Row",
        "Column",
        "Grid",
        "Wrap",
        "Stack",
        "Scroll",
        "List",
        "Switch",
        "Select",
        "Segmented",
        "SearchField",
        "Menu",
        "Popover",
        "Tooltip",
        "Reveal",
        "Disclosure",
        "Label",
        "Heading",
        "Progress",
        "Image",
        "Badge",
        "StatusDot",
        "VirtualList",
        "Sparkline",
        "LineChart",
        "BarChart",
        "Gauge",
        "Cover",
        "Slider",
        "Icon",
        "Divider",
        "Button",
        "Panel",
    ] {
        member("ui", key, "从 ui 解构后用于 JSX");
    }
    for setting in settings {
        member("settings", &setting.key, &setting.label);
    }
    if owner.is_some() {
        return items;
    }
    if tsx {
        items.extend(tags());
        items.push(C::snippet("class", "class=\"${1:gap-2}$0\"", "NSH 样式类"));
        items.push(C::snippet(
            "classList",
            "classList={{ \"${1:bg-accent}\": ${2:true} }}$0",
            "条件样式类",
        ));
        items.push(C::snippet(
            "Widget",
            "export default function Widget({ data, state, settings, ui: { Label } }) {\n  return <Label>{${1:data.clock}}</Label>\n}",
            "组件入口",
        ));
        items.push(C::snippet(
            "surfacePopup",
            "if (surface === \"popup\") return <Column>${1:}</Column>",
            "弹窗视图",
        ));
    }
    for (label, desc) in [
        ("surface", "当前视图 · bar / popup / sidebar"),
        ("button", "手势对应的按钮序号"),
        ("WidgetContext", "组件上下文类型"),
        ("onPress", "同步按钮回调"),
        ("buttonId", "当前按钮的稳定 id，其他事件为 null"),
        ("id", "视图内唯一的按钮或滑块标识"),
        ("onChange", "滑块提交时的同步回调"),
        ("disabled", "禁用滑块"),
        ("truncate", "单行截断标题或标签"),
        ("slider", "当前滑块的 id 和 value，其他事件为 null"),
        ("action", "预定义桌面动作 · actions"),
        ("state", "实例共享 JSON 对象"),
        ("settings", "当前实例的只读参数"),
        (
            "event",
            "手势、slider、init、resume、desktop、services、media、visibility、tick 或 render",
        ),
        (
            "subscribe",
            "订阅 system、desktop、services、media、media.info（宿主更新进度与音量）、visibility 或 tick，空参数停止定时更新",
        ),
        (
            "anchor",
            "弹窗对齐 start / center / end，侧栏停靠 start / end",
        ),
        ("togglePanel", "切换本实例的命名面板 · actions"),
        ("request", "动作请求 · actions"),
        (
            "controlService",
            "设备动作 · output、level、mute、connect、disconnect 和系统设置",
        ),
        (
            "controlMedia",
            "previous / toggle / next · 滑块 seek / volume（音量另需 media_volume）",
        ),
        ("background", "背景色 #RRGGBB"),
        ("foreground", "前景色 #RRGGBB"),
        ("radius", "圆角 0–18"),
        ("gap", "间距 0–16"),
    ] {
        items.push(C::new(label, desc));
    }
    items.push(C::snippet(
        "actionOverview",
        "request(\"overview\")",
        "用户手势 · 需 actions 权限",
    ));
    for name in lattide_config::WIDGET_ICONS {
        items.push(C::new(name, "图标名称"));
    }
    for name in modules() {
        let rel = relative(ctx.document, name);
        items.push(C::snippet(
            format!("import {name}"),
            format!("import ${{1:Part}} from \"{rel}\"$0"),
            "包内模块",
        ));
    }
    items
}

fn tags() -> [C; 35] {
    [
        C::snippet(
            "Panel",
            "<Panel id=\"${1:details}\">${2:}</Panel>$0",
            "命名弹窗或侧栏根节点",
        ),
        C::snippet(
            "Grid",
            "<Grid columns={2} minCell={140} gap={8}>${1:}</Grid>$0",
            "自适应网格",
        ),
        C::snippet("Wrap", "<Wrap gap={8}>${1:}</Wrap>$0", "换行排列"),
        C::snippet("Stack", "<Stack>${1:}</Stack>$0", "叠放容器"),
        C::snippet(
            "Scroll",
            "<Scroll height={180}>${1:}</Scroll>$0",
            "限高滚动",
        ),
        C::snippet(
            "Switch",
            "<Switch id=\"toggle\" label=\"启用\" checked={!!state.enabled} onChange={v => { state.enabled = v }} />$0",
            "受控开关",
        ),
        C::snippet(
            "Select",
            "<Select label=\"选择\" options={[{ id: \"first\", label: \"默认\" }]} onChange={id => { state.choice = id }} />$0",
            "单选列表",
        ),
        C::snippet(
            "Segmented",
            "<Segmented label=\"视图\" options={[{ id: \"apps\", label: \"应用\" }]} onChange={id => { state.tab = id }} />$0",
            "分段切换",
        ),
        C::snippet(
            "SearchField",
            "<SearchField label=\"搜索\"><Label rowKey=\"a\">内容</Label></SearchField>$0",
            "本地筛选",
        ),
        C::snippet(
            "Menu",
            "<Menu label=\"操作\"><Button id=\"settings\" action=\"settings\">设置</Button></Menu>$0",
            "菜单",
        ),
        C::snippet(
            "Popover",
            "<Popover label=\"说明\"><Label>详情</Label></Popover>$0",
            "浮层",
        ),
        C::snippet(
            "Tooltip",
            "<Tooltip label=\"提示\"><Icon name=\"music\" /></Tooltip>$0",
            "悬停提示",
        ),
        C::snippet(
            "Reveal",
            "<Reveal visible={true}><Label>内容</Label></Reveal>$0",
            "按条件展开",
        ),
        C::snippet(
            "Disclosure",
            "<Disclosure label=\"详情\"><Label>内容</Label></Disclosure>$0",
            "展开与折叠",
        ),
        C::snippet(
            "VirtualList",
            "<VirtualList model=\"audio\" label=\"查找设备和应用\" filterable height={260} />$0",
            "可筛选的原生设备列表",
        ),
        C::snippet(
            "Sparkline",
            "<Sparkline label=\"CPU\" points={data.samples.map(s => s.cpu)} />$0",
            "趋势线",
        ),
        C::snippet(
            "LineChart",
            "<LineChart label=\"CPU\" points={data.samples.map(s => s.cpu)} />$0",
            "折线图",
        ),
        C::snippet(
            "BarChart",
            "<BarChart label=\"内存\" points={data.samples.map(s => s.memory)} />$0",
            "柱图",
        ),
        C::snippet(
            "Gauge",
            "<Gauge label=\"内存\" value={data.samples.at(-1)?.memory ?? null} />$0",
            "环形读数",
        ),
        C::snippet("Row", "<Row gap={8}>${1:}</Row>$0", "横排容器"),
        C::snippet("Column", "<Column gap={8}>${1:}</Column>$0", "竖排容器"),
        C::snippet("List", "<List gap={6}>${1:}</List>$0", "带分隔线列表"),
        C::snippet(
            "MediaTime",
            "<Label bind=\"mediaTime\">{${1:\"\"}}</Label>$0",
            "宿主绑定 · 媒体时间",
        ),
        C::snippet(
            "KeyedList",
            "<List keyed><Row rowKey=\"${1:row-a}\">$0</Row></List>",
            "按 rowKey 保留交互状态",
        ),
        C::snippet("Label", "<Label>{${1:data.clock}}</Label>$0", "文字"),
        C::snippet("Heading", "<Heading>${1:标题}</Heading>$0", "标题"),
        C::snippet(
            "Image",
            "<Image src=\"assets/icon.png\" alt=\"图片说明\" />$0",
            "包内 PNG 或 JPEG",
        ),
        C::snippet(
            "Badge",
            "<Badge tone=\"primary\">状态</Badge>$0",
            "状态标签",
        ),
        C::snippet(
            "StatusDot",
            "<StatusDot tone=\"success\">可用</StatusDot>$0",
            "状态点与说明",
        ),
        C::snippet("Cover", "<Cover radius={12} />$0", "面板媒体封面 · media"),
        C::snippet(
            "Slider",
            "<Slider id=\"${1:level}\" label=\"${2:音量}\" value={Number(state.level ?? 35)} onChange={v => { state.level = v }} />$0",
            "面板滑块 0–100，松开提交",
        ),
        C::snippet("Progress", "<Progress value={${1:65}} />$0", "进度 0–100"),
        C::snippet("Icon", "<Icon name=\"${1:clock}\" />$0", "图标"),
        C::snippet("Divider", "<Divider />$0", "分隔线"),
        C::snippet(
            "Button",
            "<Button onPress={() => ${1:state.n = 1}}>${2:按钮}</Button>$0",
            "响应面板点击",
        ),
    ]
}

fn relative(from: &str, to: &str) -> String {
    let mut base: Vec<_> = from.split('/').collect();
    base.pop();
    let target: Vec<_> = to.split('/').collect();
    let common = base.iter().zip(&target).take_while(|(a, b)| a == b).count();
    let prefix = if common == base.len() {
        "./".to_owned()
    } else {
        "../".repeat(base.len() - common)
    };
    format!("{prefix}{}", target[common..].join("/"))
}

#[test]
fn complete_the_current_utility_after_other_classes() {
    for (source, count) in [
        ("<Column class=\"gap-2 rounded-xl", 1),
        ("<Label class = 'text-pr", 1),
        ("<Label class=\"text-no-such", 0),
        ("<Row class=\"items-", 4),
        ("<Row class=\"px-2 hover:bg-", 5),
        ("<Column class=\"focus-within:bg-ac", 1),
        ("<Label class=\"text-xs font-", 4),
    ] {
        let ctx = CompletionContext {
            document: "index.tsx",
            source,
            language: CodeLanguage::Tsx,
            line: 1,
            column: source.encode_utf16().count() + 1,
            query: "",
            trigger: None,
        };
        assert_eq!(suggest(&Files::new(), &[], ctx).len(), count, "{source}");
    }
}
