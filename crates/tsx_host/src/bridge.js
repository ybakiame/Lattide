// Only the helpers imported by the NSH compiler. Each realm renders a snapshot,
// so component getters are read once and no live bindings escape the request.
export function component(type, props) {
    return type(props);
}
export function merge(...sources) {
    return Object.assign(Object.create(null), ...sources.map(read));
}
function read(value) {
    return typeof value === "function" ? value() : value;
}
function flatten(value, out = []) {
    value = read(value);
    if (Array.isArray(value)) {
        for (const child of value) flatten(child, out);
    } else if (value != null && typeof value !== "boolean") {
        out.push(value);
    }
    return out;
}
// Panel is a root declaration, never a nested widget or a native handle.
const panels = new WeakMap();
function Panel({id, anchor, children: content, ...extra}) {
    if (typeof id !== "string" || !/^[a-z][a-z0-9_-]{0,23}$/.test(id))
        throw Error("Panel 需要有效的 id");
    if (Object.keys(extra).length || (anchor !== undefined && !["start", "center", "end"].includes(anchor)))
        throw Error("Panel 仅支持 id、anchor 和子节点");
    const root = {};
    panels.set(root, {id, anchor, content});
    return root;
}
const handlers = new WeakMap();
const nodes = new WeakSet();

function children(value) {
    const result = flatten(value);
    for (const node of result) {
        if (!nodes.has(node)) throw Error("请返回组件节点，文本请放入 Label");
    }
    return result;
}
// The table is generated from NSH at build time. Only normalized widget
// properties cross the process boundary, with the same validation as inline props.
const lookup = Object.hasOwn;
function styled(props) {
    const {class: names = "", classList = {}, ...inline} = props;
    if (typeof names !== "string" || !classList || typeof classList !== "object" || Array.isArray(classList))
        throw Error("class 需要字符串，classList 需要类名和布尔值组成的对象");
    const result = Object.create(null);
    let length = 0, count = 0;
    function add(group, enabled) {
        if (typeof enabled !== "boolean") throw Error("classList 的值必须是布尔值");
        length += group.length;
        if (length > 512) throw Error("样式类名合计最多 512 个字符");
        for (const name of group.trim().split(/\s+/)) {
            if (!name) continue;
            if (++count > 32) throw Error("每个组件最多 32 个样式类");
            if (!lookup(utilities, name)) throw Error("不支持的样式类 " + name);
            const [key, value] = utilities[name];
            if (!enabled || inline[key] !== undefined) continue;
            // Uniform spacing resets earlier axis utilities. Explicit properties win.
            if (key === "padding" || key === "margin") {
                delete result[key + "X"];
                delete result[key + "Y"];
            }
            result[key] = value;
        }
    }
    add(names, true);
    for (const key of Object.keys(classList)) add(key, classList[key]);
    if (inline.padding !== undefined) {
        delete result.paddingX;
        delete result.paddingY;
    }
    if (inline.margin !== undefined) {
        delete result.marginX;
        delete result.marginY;
    }
    if (inline.foreground !== undefined) delete result.tone;
    if (inline.background !== undefined) delete result.fill;
    return Object.assign(inline, result);
}
function make(kind, props) {
    if ("class" in props || "classList" in props) props = styled(props);
    const {gap, radius, foreground, background, tone, fill, rowKey, keyed, bind, target, volumeWheel, width, height, minWidth, maxWidth, padding, margin, paddingX, paddingY, marginX, marginY, fontSize, fontWeight, hoverFill, focusWithinFill, clip, align, justify, columns, minCell, ...rest} = props;
    const node = {kind, tone, fill, rowKey, keyed, bind, target, volumeWheel, style: {gap, radius, foreground, background}};
    const layout = {width, height, minWidth, maxWidth, padding, margin, paddingX, paddingY, marginX, marginY, fontSize, fontWeight, hoverFill, focusWithinFill, clip, align, justify, columns, minCell};
    if (Object.values(layout).some(v => v !== undefined)) node.layout = layout;
    nodes.add(node);
    if (["row", "column", "list", "grid", "wrap", "stack", "scroll"].includes(kind)) {
        node.children = children(rest.children);
        delete rest.children;
    } else if (kind === "reveal") {
        node.children = children(rest.children);
        node.visible = rest.visible;
        delete rest.children;
        delete rest.visible;
    } else if (["select","segmented","menu","disclosure","popover","tooltip"].includes(kind)) {
        node.children = children(rest.children);
        node.text = rest.label;
        node.selected = rest.selected;
        node.filterable = rest.filterable;
        for (const key of ["children","label","selected","filterable"]) delete rest[key];
    } else if (kind === "chart") {
        const {points, chart, label} = rest;
        if (!Array.isArray(points) || points.length > 60 || Array.from(points).some(p =>
            p !== null && (!Number.isInteger(p) || p < 0 || p > 100)))
            throw Error("图表数据应为 0–100 的整数或 null，最多 60 个");
        node.chart = chart;
        node.points = points;
        node.text = label;
        for (const key of ["chart","points","label"]) delete rest[key];
    } else if (kind === "virtuallist") {
        node.model = rest.model;
        node.text = rest.label;
        node.filterable = rest.filterable;
        delete rest.model;
        delete rest.label;
        delete rest.filterable;
    } else if (kind === "image") {
        node.src = rest.src;
        node.text = rest.alt;
        delete rest.src;
        delete rest.alt;
    } else if (kind === "cover") {
        // The native panel supplies the only permitted image source.
    } else if (kind === "slider") {
        const {id, label, value, disabled = false, onChange} = rest;
        if (typeof id !== "string" || typeof label !== "string" || !Number.isInteger(value)
            || value < 0 || value > 100 || typeof disabled !== "boolean"
            || (onChange !== undefined && typeof onChange !== "function") || (!disabled && !onChange))
            throw Error("Slider 需要 id、label、0–100 的整数 value 和 onChange");
        node.id = id;
        node.text = label;
        node.value = value;
        node.disabled = disabled;
        if (onChange) handlers.set(node, onChange);
        for (const key of ["id","label","value","disabled","onChange"]) delete rest[key];
    } else if (kind === "icon") {
        if (typeof rest.name !== "string") throw Error("Icon 需要 name");
        node.text = rest.name;
        delete rest.name;
    } else if (kind === "progress") {
        const value = rest.value;
        if (value != null) {
            if (!Number.isInteger(value) || value < 0 || value > 100)
                throw Error("Progress 的 value 应为 0–100 的整数");
            node.text = String(value);
        }
        delete rest.value;
    } else if (kind !== "divider") {
        const parts = flatten(rest.children);
        for (const part of parts) {
            if (typeof part !== "string" && typeof part !== "number")
                throw Error("Label、Heading、Button 仅接受文字或数字");
        }
        node.text = parts.join("");
        delete rest.children;
        if ((kind === "heading" || kind === "text") && rest.truncate !== undefined) {
            if (typeof rest.truncate !== "boolean") throw Error("truncate 应为布尔值");
            node.truncate = rest.truncate;
            delete rest.truncate;
        }
        if (kind === "button") {
            const {id, action, onPress, icon, checked, disabled} = rest;
            node.checked = checked;
            node.disabled = disabled;
            delete rest.checked;
            delete rest.disabled;
            if (id !== undefined) {
                if (typeof id !== "string" || !/^[a-z][a-z0-9_-]{0,23}$/.test(id))
                    throw Error("按钮 id 应为 1–24 个小写字母、数字、短横线或下划线，以字母开头");
                node.id = id;
            }
            delete rest.id;
            if (icon !== undefined) {
                if (typeof icon !== "string") throw Error("按钮图标应为名称");
                node.icon = icon;
            }
            delete rest.icon;
            if (action !== undefined) node.action = action;
            if (onPress !== undefined) {
                if (typeof onPress !== "function" || action !== undefined)
                    throw Error("Button 只能设置 action 或 onPress 函数");
                handlers.set(node, onPress);
            }
            delete rest.action;
            delete rest.onPress;
        }
    }
    if (Object.keys(rest).length) throw Error("不支持的组件属性 " + Object.keys(rest)[0]);
    return node;
}

// Match the native hit test order, even if child nodes were created out of order.
function controls(list, kind, out = [], hidden = false) {
    for (const node of list) {
        // Keep ordinals stable as a Reveal closes, but invalidate pending input.
        if (node.kind === kind) out.push(hidden ? {id:node.id, disabled:true} : node);
        if (node.children) controls(node.children, kind, out, hidden || node.visible === false);
    }
    return out;
}

// Retain these before evaluating the user module. Settings contain only
// primitive values, so a frozen, prototype-free object is a read-only snapshot.
const freeze = Object.freeze;
const setPrototypeOf = Object.setPrototypeOf;
export function render(Widget, {data, settings, buttonId: target, expectedPanel, slider: change}, state, event, button, surface, interactive) {
    let action, service_command, media_command, subscriptions, target_panel;
    function claim() {
        if (action !== undefined || service_command !== undefined || media_command !== undefined || target_panel !== undefined)
            throw Error("一次手势只能请求一个动作");
    }
    function togglePanel(id) {
        if (!interactive) return;
        if (typeof id !== "string" || !/^[a-z][a-z0-9_-]{0,23}$/.test(id))
            throw Error("面板标识无效");
        claim();
        target_panel = id;
    }
    function subscribe(...events) {
        subscriptions ??= { tick: false, media: false, visibility: false, desktop: false };
        for (const name of events) {
            if (name === "media.info") {
                subscriptions.media_info = true;
                continue;
            }
            if (name !== "system" && name !== "services" && name !== "tick" && name !== "media" && name !== "visibility" && name !== "desktop")
                throw Error("未知订阅事件");
            subscriptions[name] = true;
        }
    }
    function request(key) {
        if (!interactive) return;
        if (typeof key !== "string") throw Error("动作名称必须是字符串");
        claim();
        action = key;
    }
    let changing = false;
    function controlMedia(command, value) {
        if (command === "seek" || command === "volume") {
            if (!changing) return;
            if (value !== change.value) throw Error("媒体滑块必须提交本次手势的原值");
            claim();
            media_command = {[command]: value};
            return;
        }
        if (!interactive) return;
        if (command !== "previous" && command !== "toggle" && command !== "next")
            throw Error("未知媒体指令");
        claim();
        media_command = command;
    }
    function controlService(command, id, value) {
        if (command === "level") {
            if (!changing) return;
            if (value !== change.value) throw Error("音量必须使用本次滑块手势的值");
        } else if (!interactive) return;
        claim();
        switch (command) {
            case "output": case "connect": case "disconnect":
                service_command = {[command]: id};
                break;
            case "mute": case "level":
                service_command = {[command]: [id, value]};
                break;
            case "bluetoothSettings": case "networkSettings": case "soundSettings":
                service_command = command;
                break;
            default: throw Error("未知系统服务指令");
        }
    }
    for (const service of data.services ?? []) {
        for (const item of service.items) freeze(item);
        freeze(service.items);
        freeze(service);
    }
    if (data.services) freeze(data.services);
    if (data.serviceResult) {
        const cmd = data.serviceResult.command;
        if (cmd.level) freeze(cmd.level);
        if (cmd.mute) freeze(cmd.mute);
        freeze(cmd);
        freeze(data.serviceResult);
    }
    if (data.samples) { for (const sample of data.samples) freeze(sample); freeze(data.samples); }
    if (data.screen) freeze(data.screen);
    if (data.player) freeze(data.player);
    if (data.desktop) {
        for (const space of data.desktop.workspaces) freeze(space);
        freeze(data.desktop.workspaces);
        if (data.desktop.active) freeze(data.desktop.active);
        freeze(data.desktop);
    }
    if (data.mediaResult) {
        freeze(data.mediaResult.command);
        freeze(data.mediaResult);
    }
    const buttonId = event === "button" ? target ?? null : null;
    const slider = event === "slider" ? freeze(change) : null;
    const snapshot = freeze({...data, event, button, buttonId, slider});
    freeze(setPrototypeOf(settings, null));
    const ui = freeze({Panel, Row, Column, Grid, Wrap, Stack, Scroll, List, VirtualList, Sparkline, LineChart, BarChart, Gauge, Image, Badge, StatusDot, Switch, Select, Segmented, Menu, Popover, Tooltip, Disclosure, Reveal, SearchField, Label, Heading, Button, Divider, Icon, Progress, Cover, Slider});
    const root = read(Widget(freeze({ui, data: snapshot, settings, state, event, button, buttonId, slider, surface, subscribe, request, togglePanel, controlMedia, controlService})));
    const declaration = panels.get(root);
    if (declaration && surface === "bar") throw Error("Panel 只能作为弹窗或侧栏的根节点");
    const panel = declaration && {id: declaration.id, anchor: declaration.anchor ?? (surface === "sidebar" ? "end" : "center")};
    const tree = children(declaration ? declaration.content : root);
    // A queued gesture may arrive after state has switched the named root.
    if ((slider || event === "button") && expectedPanel && panel?.id !== expectedPanel)
        return {nodes:tree, skipped:true};
    if (slider) {
        const node = controls(tree, "slider").find(n => n.id === slider.id);
        if (!node || node.disabled) return {nodes:tree, skipped:true};
        changing = true;
        if (handlers.get(node)(slider.value)?.then) throw Error("onChange 仅支持同步函数");
        changing = false;
    }
    if (interactive && event === "button") {
        const list = controls(tree, "button");
        const node = buttonId === null ? list[button - 1] : list.find(n => n.id === buttonId);
        if (!node && buttonId !== null) return { nodes: tree, skipped: true };
        if (!node) throw Error("未找到指定按钮");
        if (node.disabled) return {nodes:tree, skipped:true};
        if (node.action !== undefined) request(node.action);
        const handler = handlers.get(node);
        if (handler && handler()?.then) throw Error("onPress 仅支持同步函数");
    }
    return {nodes: tree, panel, target_panel, action, service_command, media_command, subscriptions};
}
export const Row = props => make("row", props);
export const Column = props => make("column", props);
export function Switch({id,label,checked,disabled=false,onChange,...style}) {
    if (typeof checked !== "boolean" || typeof onChange !== "function")
        throw Error("Switch 需要 checked 和 onChange");
    return make("button",{...style,id,checked,disabled,children:label,onPress:()=>onChange(!checked)});
}
function choice(kind,{label,options,selected,onChange,filterable,...style}) {
    if (!Array.isArray(options) || typeof onChange !== "function") throw Error("选择器需要选项和 onChange");
    const children = options.map(({id,label,disabled})=>make("button",{id,disabled,children:label,onPress:()=>onChange(id)}));
    return make(kind,{...style,label,selected,filterable,children});
}
export const Select = props=>choice("select",props);
export const Segmented = props=>choice("segmented",props);
export const Menu = props=>make("menu",props);
export const Popover = props=>make("popover",props);
export const Tooltip = props=>make("tooltip",props);
export const Reveal = props => make("reveal", props);
export const Disclosure = props=>make("disclosure",props);
export function SearchField({label,...props}) {
    const list = make("list",{...props,keyed:true});
    list.filterable = true;
    list.text = label;
    return list;
}
export const Sparkline = props => make("chart", {...props, chart:"sparkline"});
export const LineChart = props => make("chart", {...props, chart:"line"});
export const BarChart = props => make("chart", {...props, chart:"bars"});
export const Gauge = ({value,...props}) => make("chart", {...props, chart:"ring", points:[value]});
export const VirtualList = props => make("virtuallist", props);
export const Image = props => make("image", props);
export const Badge = props => make("badge", props);
export const StatusDot = props => make("statusdot", props);
export const Grid = props => make("grid", props);
export const Wrap = props => make("wrap", props);
export const Stack = props => make("stack", props);
export const Scroll = props => make("scroll", props);
export const List = props => make("list", props);
export const Label = props => make("text", props);
export const Heading = props => make("heading", props);
export const Button = props => make("button", props);
export const Divider = props => make("divider", props);
export const Icon = props => make("icon", props);
export const Progress = props => make("progress", props);
export const Cover = props => make("cover", props ?? {});
export const Slider = props => make("slider", props);
