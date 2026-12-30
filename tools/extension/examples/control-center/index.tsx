import { Volume } from "./components/Volume.tsx"

export default function ControlCenter({ ui, surface, settings, data }) {
    const { Column, Heading } = ui
    const volume = <Volume ui={ui} value={settings.volume} compact={surface === "bar"} />
    if (surface === "bar") return volume
    return <Column gap={8}>
        <Heading>控制中心 · {data.clock}</Heading>
        {volume}
    </Column>
}
