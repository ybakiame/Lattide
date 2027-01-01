export default function SystemMonitor({ data, ui, surface, subscribe }: WidgetContext) {
    const { Panel, Column, Grid, Heading, Label, Sparkline, Gauge, LineChart, BarChart } = ui
    subscribe("system")
    const cpu = data.samples.map(s => s.cpu)
    const memory = data.samples.map(s => s.memory)
    if (surface === "bar") return <Sparkline label="CPU" points={cpu} />
    return <Panel id={surface === "popup" ? "load" : "load-side"} anchor="end">
        <Column class="gap-3">
            <Heading>系统负载</Heading>
            <Grid columns={2} minCell={130} class="gap-2">
                <Gauge label="处理器" value={cpu.at(-1) ?? null} tone="primary" />
                <Gauge label="物理内存" value={memory.at(-1) ?? null} class="text-success" />
            </Grid>
            <Label class="text-muted" classList={{ "text-warning": !cpu.length }}>最近 {cpu.length} 个采样点 · 缺测处留空</Label>
            <LineChart label="CPU 使用率" points={cpu} />
            <BarChart label="内存使用率" points={memory} tone="success" />
        </Column>
    </Panel>
}
