export default function Widget({ data, state, settings, surface, ui }) {
  const { Row, Column, Heading, Label, Button, Progress, Icon } = ui
  const { accent, radius, target, showClock } = settings
  const n = Math.min(target, state.n ?? 0)
  if (surface === "bar") return <Row gap={4}>
    {showClock && <Label>{data.clock}</Label>}
    <Label background={accent} foreground="#E0FFF5" radius={radius}>{n} / {target}</Label>
  </Row>
  if (surface === "popup") return <Column gap={12}>
    <Heading>今日进度 · {n} / {target}</Heading>
    <Progress value={Math.round(n * 100 / target)} />
    <Row gap={8}>
      <Button radius={radius} onPress={() => state.n = Math.min(target, n + 1)}>完成一次</Button>
      <Button radius={radius} onPress={() => state.n = Math.max(0, n - 1)}>撤回一次</Button>
    </Row>
  </Column>
  return <Column gap={12}>
    <Row gap={8}><Icon name={settings.icon} /><Heading>潮汐计数</Heading></Row>
    <Label>{data.date}{showClock ? " · " + data.clock : ""}</Label>
    <Progress value={Math.round(n * 100 / target)} />
    <Label>已完成 {n} 次</Label>
    <Button radius={radius} onPress={() => state.n = Math.min(target, n + 1)}>完成一次</Button>
    <Button radius={radius} onPress={() => state.n = 0}>重置</Button>
  </Column>
}
