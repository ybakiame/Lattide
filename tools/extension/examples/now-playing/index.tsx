import { compact, elapsed } from "./format.ts"

export default function NowPlaying({ data, surface, ui, subscribe, controlMedia }: WidgetContext) {
    const { Row, Column, Icon, Heading, Label, Progress, Button } = ui
    subscribe("media", "visibility")
    const player = data.player
    if (!player) {
        return surface === "bar" ? <Icon name="music" />
            : <Row gap={6}><Icon name="music" /><Label>暂无媒体</Label></Row>
    }

    const { title, artist, playing, positionMs, durationMs } = player
    if (surface === "bar") {
        return <Row gap={4}>
            <Icon name={playing ? "music" : "pause"} />
            <Label>{compact(title)}</Label>
        </Row>
    }

    const timing = positionMs !== null && durationMs !== null && durationMs > 0
        ? <Column gap={4}>
            <Progress value={Math.floor(positionMs * 100 / durationMs)} />
            <Label>{elapsed(positionMs)} / {elapsed(durationMs)}</Label>
        </Column>
        : null

    const transport = (player.canPrevious || player.canToggle || player.canNext)
        ? <Row gap={6}>
            {player.canPrevious &&
                <Button id="previous" icon="skip-back" radius={12} onPress={() => controlMedia("previous")}>上一曲</Button>}
            {player.canToggle &&
                <Button id="toggle" icon={playing ? "pause" : "play"} radius={12} onPress={() => controlMedia("toggle")}>{playing ? "暂停" : "播放"}</Button>}
            {player.canNext &&
                <Button id="next" icon="skip-forward" radius={12} onPress={() => controlMedia("next")}>下一曲</Button>}
        </Row>
        : null

    return <Column gap={10}>
        <Row gap={8}>
            <Icon name={playing ? "music" : "pause"} />
            <Heading>{title}</Heading>
        </Row>
        {artist.length > 0 && <Label>{artist}</Label>}
        {timing}
        {transport}
    </Column>
}
