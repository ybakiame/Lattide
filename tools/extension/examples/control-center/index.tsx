import { Volume } from "./components/Volume.tsx"
import { percent } from "./format.ts"

type Context = WidgetContext<{ page?: string }, { rows: number }>

export default function ControlCenter({ ui, state, surface, data, subscribe, controlService, settings }: Context) {
    const { Column, Row, Heading, Label, Icon, Panel, Menu, Button, Segmented, Select,
        StatusDot, Reveal, SearchField, VirtualList, Disclosure, Grid, Badge } = ui
    subscribe("services")
    const service = (domain: ServiceDomain) => data.services.find(s => s.domain === domain)
    const audio = service("audio")
    const items = audio?.items ?? []
    const outputs = items.filter(r => r.kind === "output")
    const primary = outputs.find(r => r.primary)
    const choices = primary && outputs.indexOf(primary) >= 16
        ? [...outputs.slice(0, 15), primary] : outputs.slice(0, 16)
    if (surface === "bar") return <Row gap={4} volumeWheel={primary?.level == null ? undefined : primary.id}>
        <Icon name={primary?.muted ? "volume-x" : "volume"} />
        <Label>{percent(primary?.level)}</Label>
    </Row>
    const page = state.page ?? "apps"
    const sessions = items.filter(r => r.kind === "session" && r.output === primary?.id && (r.level != null || r.muted != null))
    const receipt = data.serviceResult?.outcome
    const pending = receipt === "pending"
    const message = pending ? "等待系统确认" : receipt === "failed" ? "操作未完成，请重试"
        : receipt === "stale" ? "设备已变化，请重新选择" : ""
    const locked = pending || (audio?.status !== "ready" && audio?.status !== "partial")
    const power = service("power")?.items ?? []
    const battery = power.find(r => r.kind === "battery")
    const mains = power.find(r => r.kind === "mains")
    const network = service("network")?.items.find(r => r.primary || r.active)
    const paired = service("bluetooth")?.items.filter(r => r.kind === "bluetooth" && r.active)
    const devices = page === "devices"
    return <Panel id={surface === "popup" ? "center" : "center-side"} anchor="end">
        <Column gap={10}>
            <Row align="center" justify="between">
                <Heading>控制中心</Heading>
                <Menu label="系统设置">
                    <Button id="sound" onPress={() => controlService("soundSettings")}>声音</Button>
                    <Button id="wifi" onPress={() => controlService("networkSettings")}>网络</Button>
                    <Button id="radio" onPress={() => controlService("bluetoothSettings")}>蓝牙</Button>
                </Menu>
            </Row>
            <Segmented label="控制中心页面" selected={page} options={[
                { id: "apps", label: "应用" }, { id: "devices", label: "设备" }, { id: "system", label: "系统" }
            ]} onChange={id => { state.page = id }} />
            <Reveal visible={message.length > 0}><Label tone="warning">{message}</Label></Reveal>
            {page === "apps" && outputs.length > 0 &&
                <Select label="声音输出" filterable selected={primary ? "out-" + primary.id : null}
                    options={choices.map(r => ({ id: "out-" + r.id, label: r.name, disabled: locked }))}
                    onChange={key => {
                        const output = outputs.find(r => "out-" + r.id === key)
                        if (!locked && output && !output.primary) controlService("output", output.id)
                    }} />}
            {page === "apps" && (primary
                ? <Volume ui={ui} item={primary} control={controlService} locked={locked} />
                : <Label>默认输出不可用</Label>)}
            {page === "apps" && primary && (sessions.length
                ? <SearchField label="筛选当前输出的应用" gap={8}>
                    {sessions.slice(0, settings.rows).map(r => <Volume ui={ui} item={r} rowKey={"app-" + r.id}
                        control={controlService} locked={locked} />)}
                </SearchField>
                : <Label tone="muted">当前输出没有可调应用</Label>)}
            {page === "apps" && <Disclosure label="全部音频会话">
                <VirtualList model="audio" label="输出和应用" height={220} filterable />
            </Disclosure>}
            {devices && <VirtualList model="network" label="网络" height={180} filterable />}
            {devices && <VirtualList model="bluetooth" label="蓝牙" height={180} filterable />}
            {page === "system" && <Grid columns={2} minCell={140} gap={8}>
                <Column fill="inset" radius={12} padding={10} gap={6}>
                    <Icon name="wifi" /><Label truncate>{network?.name ?? "未连接网络"}</Label>
                    <StatusDot tone={network ? "success" : "muted"}>{network ? "已连接" : "离线"}</StatusDot>
                </Column>
                <Column fill="inset" radius={12} padding={10} gap={6}>
                    <Icon name="bluetooth" /><Label>蓝牙</Label>
                    <Badge>{paired ? paired.length + " 台已连接" : "状态未知"}</Badge>
                </Column>
                <Column fill="inset" radius={12} padding={10} gap={6}>
                    <Icon name="power" /><Label>{mains?.active == null ? "供电未知" : mains.active ? "外接电源" : "电池供电"}</Label>
                    {battery && <Badge>{battery.charging ? "充电中 " : "剩余 "}{percent(battery.level)}</Badge>}
                </Column>
            </Grid>}
        </Column>
    </Panel>
}
