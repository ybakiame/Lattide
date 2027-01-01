interface VolumeProps {
    ui: WidgetUI
    item: ServiceDevice
    control: WidgetContext["controlService"]
    rowKey?: string
    locked: boolean
}

export function Volume({ ui, item, control, rowKey, locked }: VolumeProps) {
    const { Column, Row, Label, Slider, Switch } = ui
    const { id, name, level, muted } = item
    return <Column rowKey={rowKey} class="px-2 py-1.5 gap-1 rounded-lg hover:bg-inset focus-within:bg-accent">
        <Row gap={6} align="center">
            <Label truncate class="text-sm font-medium">{name}</Label>
            {level === null && <Label class="text-xs text-muted">音量不可用</Label>}
            {muted !== null && <Switch id={"mute-" + id} checked={muted} disabled={locked}
                label="静音" onChange={v => control("mute", id, v)} />}
        </Row>
        {level !== null && <Slider id={"level-" + id} target={id} volumeWheel={item.primary ? id : undefined} label={name + "音量"}
            value={level} disabled={locked} onChange={v => control("level", id, v)} />}
    </Column>
}
