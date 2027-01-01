import { percent } from "../format.ts"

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
    return <Column rowKey={rowKey} gap={4}>
        <Row gap={6} align="center">
            <Label truncate>{name}</Label>
            <Label tone="muted">{percent(level)}</Label>
            {muted !== null && <Switch id={"mute-" + id} checked={muted} disabled={locked}
                label="静音" onChange={v => control("mute", id, v)} />}
        </Row>
        {level !== null && <Slider id={"level-" + id} target={id} label={name + "音量"}
            value={level} disabled={locked} onChange={v => control("level", id, v)} />}
    </Column>
}
