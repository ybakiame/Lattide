export default function Devices({ data, surface, ui, subscribe, controlService }: WidgetContext) {
    const { Row, SearchField, Grid, Column, Label, Icon, Panel, Button, Heading, Slider } = ui
    subscribe("services")
    const service = (domain: ServiceDomain) => data.services.find(s => s.domain === domain)
    const audio = service("audio")
    const devices = audio?.items ?? []
    const output = devices.find(r => r.kind === "output" && r.primary)
    const level = output?.level
    const percent = level == null ? "—" : level + "%"
    if (surface === "bar") {
        return <Row gap={4}><Icon name="volume" /><Label>{percent}</Label></Row>
    }
    const profile = service("network")?.items.find(r => r.primary || r.kind === "wifi" && r.active)
    const connected = service("bluetooth")?.items.find(r => r.kind === "bluetooth" && r.active)
    const battery = service("power")?.items.find(r => r.kind === "battery")
    const result = data.serviceResult?.outcome
    return <Panel id={surface === "sidebar" ? "devices-side" : "devices"} anchor="end">
        <Column gap={8}>
            <Heading truncate>{output?.name ?? "默认输出不可用"} · {percent}</Heading>
            {output && level != null &&
                <Slider target={output.id} id={"master-" + output.id} label="默认输出音量" value={level}
                    onChange={v => controlService("level", output.id, v)} />}
            {devices.filter(r => r.kind === "output" && !r.primary).slice(0, 3).map(r =>
                <Button id={"output-" + r.id} onPress={() => controlService("output", r.id)}>{r.name}</Button>)}
            <SearchField label="筛选应用" gap={6}>
                {devices.filter(r => r.kind === "session" && r.level !== null).slice(0, 12).map(r =>
                    <Column rowKey={"app-" + r.id} gap={4}>
                        <Label truncate>{r.name}</Label>
                        <Slider id={"level-" + r.id} target={r.id} label={r.name} value={r.level ?? 0}
                            onChange={v => controlService("level", r.id, v)} />
                    </Column>)}
            </SearchField>
            {result === "failed" && <Label>未确认切换，请检查声音设置</Label>}
            {result === "stale" && <Label>设备已变化，请重试</Label>}
            <Grid columns={2} minCell={148} gap={8}>
            {profile && <Label truncate>网络 · {profile.name}</Label>}
            {connected && <Label truncate>蓝牙 · {connected.name}</Label>}
            {battery && battery.level !== null && <Label>电池 · {battery.level}%</Label>}
            </Grid>
        </Column>
    </Panel>
}
