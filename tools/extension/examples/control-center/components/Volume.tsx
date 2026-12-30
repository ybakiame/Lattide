import { percent } from "../format.ts"

export function Volume({ ui, value, compact }) {
    const { Row, Label, Progress } = ui
    return <Row gap={4}>
        <Label>音量 {percent(value)}</Label>
        {!compact && <Progress value={value} />}
    </Row>
}
