import { compact, elapsed } from "./format.ts"

type PreviewState = { position?: number; volume?: number }

export default function NowPlaying({ data, state, surface, ui, subscribe, controlMedia }: WidgetContext<PreviewState>) {
    const { Panel, Row, Column, Icon, Heading, Label, Progress, Button, Cover, Slider } = ui
    subscribe("media", "visibility")
    const details = (content: JSX.Element) => surface === "sidebar"
        ? <Panel id="player-side" anchor="end">{content}</Panel>
        : <Panel id="player" anchor="center">{content}</Panel>
    const player = data.player
    if (!player) {
        return surface === "bar" ? <Icon name="music" />
            : details(<Row gap={6}><Icon name="music" /><Label>暂无媒体</Label></Row>)
    }

    const { title, artist, playing, positionMs, durationMs } = player
    if (surface === "bar") {
        return <Row gap={4}>
            <Icon name={playing ? "music" : "pause"} />
            <Label>{compact(title)}</Label>
        </Row>
    }

    const previewPosition = data.preview ? state.position : undefined
    const timing = positionMs !== null && durationMs !== null && durationMs > 0
        ? <Column gap={4}>
            {player.canSeek
                ? <Slider id="position" label="播放进度"
                    value={previewPosition ?? Math.min(100, Math.floor(positionMs * 100 / durationMs))}
                    onChange={value => {
                        if (data.preview) state.position = value
                        else controlMedia("seek", value)
                    }} />
                : <Progress value={Math.min(100, Math.floor(positionMs * 100 / durationMs))} />}
            <Label>{elapsed(previewPosition === undefined ? positionMs : durationMs * previewPosition / 100)} / {elapsed(durationMs)}</Label>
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

    const metadata = <Column gap={4}>
        <Heading truncate>{title}</Heading>
        {artist.length > 0 && <Label truncate>{artist}</Label>}
    </Column>
    const volume = data.preview ? state.volume ?? player.volume : player.volume
    const mixer = <Row gap={8}>
        <Icon name="volume" />
        <Slider id="volume" label="播放器音量" value={volume ?? 0} disabled={volume === null}
            onChange={value => {
                if (data.preview) state.volume = value
                else controlMedia("volume", value)
            }} />
        <Label>{volume === null ? "—" : volume + "%"}</Label>
    </Row>

    return details(<Column gap={10}>
        <Row gap={12}>
            <Cover radius={12} />
            {metadata}
        </Row>
        {timing}
        {transport}
        {mixer}
    </Column>)
}
